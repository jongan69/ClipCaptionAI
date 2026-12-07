import {Database} from 'bun:sqlite';
import {createHash, randomUUID} from 'node:crypto';
import {lstatSync, realpathSync} from 'node:fs';
import path from 'node:path';

const idPattern = /^[A-Za-z0-9_.:-]{1,180}$/;
const hashPattern = /^[a-f0-9]{64}$/;
const maxAttempts = 5;

function id(input) {
  if (typeof input !== 'string' || !idPattern.test(input)) throw new Error('Invalid intake ID.');
  return input;
}
function size(input) {
  if (!Number.isSafeInteger(input) || input < 1) throw new Error('Invalid media size.');
  return input;
}
function sha(input) {
  if (typeof input !== 'string' || !hashPattern.test(input))
    throw new Error('Invalid media SHA-256.');
  return input;
}
function jobKey(workspace, connection, generation, item, revision) {
  return createHash('sha256')
    .update(JSON.stringify([workspace, connection, generation, item, revision]))
    .digest('hex');
}

// Internal pilot. The calling host owns grant confirmation, path permissions,
// actual archive verification and workspace authentication. Never expose this
// adapter itself as an HTTP route or let external strings identify a workspace.
export function openIntakeQueue(filename, {now = Date.now} = {}) {
  if (!path.isAbsolute(filename)) throw new Error('A private absolute queue path is required.');
  const parent = path.dirname(filename);
  const folder = lstatSync(parent);
  if (!folder.isDirectory() || (folder.mode & 0o077) !== 0 || realpathSync(parent) !== parent)
    throw new Error('Queue directory must be canonical and private.');
  const existing = lstatSync(filename, {throwIfNoEntry: false});
  if (existing && (!existing.isFile() || realpathSync(filename) !== filename))
    throw new Error('Existing queue must be a regular file.');
  const db = new Database(filename, {strict: true});
  db.exec('PRAGMA busy_timeout=3000; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;');
  db.exec(`
    CREATE TABLE IF NOT EXISTS intake_connections (
      workspace TEXT NOT NULL, connection TEXT NOT NULL, generation INTEGER NOT NULL DEFAULT 1,
      active INTEGER NOT NULL DEFAULT 1 CHECK(active IN (0,1)),
      PRIMARY KEY(workspace, connection)
    ) STRICT;
    CREATE TABLE IF NOT EXISTS intake_jobs (
      id TEXT PRIMARY KEY, workspace TEXT NOT NULL, connection TEXT NOT NULL,
      generation INTEGER NOT NULL, item TEXT NOT NULL, revision TEXT NOT NULL,
      kind TEXT NOT NULL CHECK (kind IN ('image','video')),
      bytes INTEGER NOT NULL, expected_sha TEXT,
      status TEXT NOT NULL DEFAULT 'queued'
        CHECK(status IN ('queued','processing','complete','needs-review','revoked')),
      available_at INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0,
      lease_until INTEGER, fence TEXT, verified_sha TEXT, asset TEXT
    ) STRICT;
    CREATE INDEX IF NOT EXISTS intake_claim ON intake_jobs(workspace,status,available_at,id);
  `);
  const query = (sql, ...bindings) => db.query(sql).get(...bindings);
  const write = (sql, ...bindings) => db.query(sql).run(...bindings);
  const tx = (fn) => db.transaction(fn).immediate();
  const current = (workspace, connection) =>
    query(
      'SELECT generation,active FROM intake_connections WHERE workspace=? AND connection=?',
      workspace,
      connection,
    );
  const read = (workspace, job) =>
    query(
      'SELECT id,connection,generation,item,revision,kind,bytes,expected_sha,status,attempts,verified_sha,asset FROM intake_jobs WHERE workspace=? AND id=?',
      id(workspace),
      id(job),
    );

  return {
    close: () => db.close(),
    read,
    link(workspace, connection) {
      id(workspace);
      id(connection);
      return tx(() => {
        const row = current(workspace, connection);
        if (!row) {
          write(
            'INSERT INTO intake_connections(workspace,connection) VALUES (?,?)',
            workspace,
            connection,
          );
          return 1;
        }
        if (row.active) return row.generation;
        write(
          'UPDATE intake_connections SET active=1,generation=generation+1 WHERE workspace=? AND connection=?',
          workspace,
          connection,
        );
        return row.generation + 1;
      });
    },
    revoke(workspace, connection) {
      id(workspace);
      id(connection);
      return tx(() => {
        write(
          'UPDATE intake_connections SET active=0 WHERE workspace=? AND connection=?',
          workspace,
          connection,
        );
        return write(
          "UPDATE intake_jobs SET status='revoked',fence=NULL,lease_until=NULL WHERE workspace=? AND connection=? AND status IN ('queued','processing')",
          workspace,
          connection,
        ).changes;
      });
    },
    enqueue({workspace, connection, item, revision, kind, bytes, expectedSha = null}) {
      [workspace, connection, item, revision].forEach(id);
      size(bytes);
      if (expectedSha !== null) sha(expectedSha);
      if (!['image', 'video'].includes(kind)) throw new Error('Unsupported media kind.');
      return tx(() => {
        const grant = current(workspace, connection);
        if (!grant?.active) throw new Error('Source is not linked.');
        const key = jobKey(workspace, connection, grant.generation, item, revision);
        const prior = read(workspace, key);
        if (prior) {
          if (prior.kind !== kind || prior.bytes !== bytes || prior.expected_sha !== expectedSha)
            throw new Error('Source revision conflicts with existing intake.');
          return prior;
        }
        write(
          'INSERT INTO intake_jobs(id,workspace,connection,generation,item,revision,kind,bytes,expected_sha,available_at) VALUES (?,?,?,?,?,?,?,?,?,?)',
          key,
          workspace,
          connection,
          grant.generation,
          item,
          revision,
          kind,
          bytes,
          expectedSha,
          now(),
        );
        return read(workspace, key);
      });
    },
    claim(workspace, leaseMs = 60_000) {
      id(workspace);
      if (!Number.isInteger(leaseMs) || leaseMs < 1000 || leaseMs > 900_000)
        throw new Error('Invalid lease duration.');
      return tx(() => {
        const at = now();
        write(
          "UPDATE intake_jobs SET status='needs-review',fence=NULL,lease_until=NULL WHERE workspace=? AND status='processing' AND lease_until<=? AND attempts>=?",
          workspace,
          at,
          maxAttempts,
        );
        const row = query(
          `SELECT j.id FROM intake_jobs j JOIN intake_connections c
            ON j.workspace=c.workspace AND j.connection=c.connection AND j.generation=c.generation
            WHERE j.workspace=? AND c.active=1 AND j.attempts<? AND
            ((j.status='queued' AND j.available_at<=?) OR (j.status='processing' AND j.lease_until<=?))
            ORDER BY j.available_at,j.id LIMIT 1`,
          workspace,
          maxAttempts,
          at,
          at,
        );
        if (!row) return null;
        const fence = randomUUID();
        const leaseUntil = at + leaseMs;
        write(
          "UPDATE intake_jobs SET status='processing',attempts=attempts+1,fence=?,lease_until=? WHERE id=?",
          fence,
          leaseUntil,
          row.id,
        );
        return {...read(workspace, row.id), fence, leaseUntil};
      });
    },
    renew(workspace, job, fence, leaseMs = 60_000) {
      [workspace, job, fence].forEach(id);
      if (!Number.isInteger(leaseMs) || leaseMs < 1000 || leaseMs > 900_000)
        throw new Error('Invalid lease duration.');
      const at = now();
      return (
        write(
          "UPDATE intake_jobs SET lease_until=MAX(lease_until,?) WHERE workspace=? AND id=? AND status='processing' AND fence=? AND lease_until>?",
          at + leaseMs,
          workspace,
          job,
          fence,
          at,
        ).changes === 1
      );
    },
    complete(workspace, job, fence, receipt) {
      [workspace, job, fence].forEach(id);
      id(receipt.asset);
      size(receipt.bytes);
      sha(receipt.sha256);
      return tx(() => {
        const row = read(workspace, job);
        if (
          !row ||
          receipt.bytes !== row.bytes ||
          (row.expected_sha && row.expected_sha !== receipt.sha256)
        )
          throw new Error('Archive receipt does not match the queued media.');
        return (
          write(
            `UPDATE intake_jobs SET status='complete',verified_sha=?,asset=?,fence=NULL,lease_until=NULL
          WHERE workspace=? AND id=? AND status='processing' AND fence=? AND lease_until>?`,
            receipt.sha256,
            receipt.asset,
            workspace,
            job,
            fence,
            now(),
          ).changes === 1
        );
      });
    },
    retry(workspace, job, fence) {
      [workspace, job, fence].forEach(id);
      const at = now();
      return (
        write(
          `UPDATE intake_jobs SET
        status=CASE WHEN attempts>=? THEN 'needs-review' ELSE 'queued' END,
        available_at=?+attempts*60000,fence=NULL,lease_until=NULL
        WHERE workspace=? AND id=? AND status='processing' AND fence=? AND lease_until>?`,
          maxAttempts,
          at,
          workspace,
          job,
          fence,
          at,
        ).changes === 1
      );
    },
  };
}
