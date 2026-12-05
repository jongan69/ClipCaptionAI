import {Database} from 'bun:sqlite';
import {createHash, randomUUID} from 'node:crypto';
export const workerDigest = (bytes) => createHash('sha256').update(bytes).digest('hex');
export const workerVersion = 'windows-luma-preview/1';
export function workerError(status, message) {
  return Object.assign(new Error(message), {status});
}
const denyTransfer = () => ({allowed: false, maxBytesPerSecond: 0, validUntil: 0});
export function validateWorkerReport(body, job) {
  const fields = [
    'version',
    'jobId',
    'leaseId',
    'attempt',
    'task',
    'assetId',
    'identity',
    'sourceSha256',
    'mediaSha256',
    'processingVersion',
  ];
  for (const field of fields)
    if (body[field] !== job[field]) throw workerError(409, 'Result assignment mismatch');
  const p = body.payload;
  if (
    !p ||
    !Number.isFinite(p.duration) ||
    p.duration <= 0 ||
    p.duration > job.limits.maxDurationSeconds ||
    body.durationSeconds !== p.duration ||
    !Array.isArray(p.samples) ||
    p.samples.length !== 3 ||
    !Array.isArray(p.flags) ||
    p.flags.length > 20 ||
    p.flags.some((f) => typeof f !== 'string' || f.length > 120) ||
    typeof p.coverage !== 'string' ||
    p.coverage.length > 1000 ||
    !p.video ||
    !Number.isInteger(p.video.width) ||
    !Number.isInteger(p.video.height) ||
    p.video.width <= 0 ||
    p.video.height <= 0 ||
    p.video.width * p.video.height > job.limits.maxPixels
  )
    throw workerError(422, 'Invalid quality report');
  let previous = -1;
  for (const s of p.samples) {
    if (
      !Number.isFinite(s.seconds) ||
      s.seconds <= previous ||
      s.seconds < 0 ||
      s.seconds > p.duration ||
      !Number.isFinite(s.meanLuma) ||
      s.meanLuma < 0 ||
      s.meanLuma > 255 ||
      ![s.darkFraction, s.brightFraction].every((v) => Number.isFinite(v) && v >= 0 && v <= 1)
    )
      throw workerError(422, 'Invalid quality sample');
    previous = s.seconds;
  }
}
export function createWorkerPilotStore(file, clock = () => Math.floor(Date.now() / 1000)) {
  const db = new Database(file, {create: true});
  db.exec(`PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
    CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY, worker TEXT NOT NULL, spec TEXT NOT NULL, state TEXT NOT NULL,
      attempt INTEGER NOT NULL DEFAULT 0, lease TEXT, expires INTEGER, retry_at INTEGER NOT NULL DEFAULT 0,
      processing_key TEXT UNIQUE NOT NULL);
    CREATE TABLE IF NOT EXISTS evidence(job TEXT PRIMARY KEY REFERENCES jobs(id), worker TEXT NOT NULL,
      idem TEXT UNIQUE NOT NULL, digest TEXT NOT NULL, body TEXT NOT NULL, accepted INTEGER NOT NULL);`);
  function enqueue(spec, worker) {
    const key = workerDigest(
      JSON.stringify([spec.assetId, spec.identity, spec.task, spec.processingVersion]),
    );
    db.query('INSERT INTO jobs(id,worker,spec,state,processing_key) VALUES(?,?,?,?,?)').run(
      spec.jobId,
      worker,
      JSON.stringify(spec),
      'queued',
      key,
    );
  }
  function row(id, worker) {
    const r = db.query('SELECT * FROM jobs WHERE id=? AND worker=?').get(id, worker);
    if (!r) throw workerError(403, 'Job not assigned to this worker');
    return r;
  }
  function job(r) {
    return {
      ...JSON.parse(r.spec),
      leaseId: r.lease,
      attempt: r.attempt,
      expiresAt: r.expires,
      transfer: denyTransfer(),
    };
  }
  function leased(id, worker, input) {
    const r = row(id, worker);
    if (
      r.state !== 'leased' ||
      input.leaseId !== r.lease ||
      input.attempt !== r.attempt ||
      input.identity !== JSON.parse(r.spec).identity
    )
      throw workerError(409, 'Lease mismatch');
    if (r.expires <= clock()) throw workerError(410, 'Lease expired');
    return r;
  }
  const claim = db.transaction((worker) => {
    const active = db
      .query("SELECT * FROM jobs WHERE worker=? AND state='leased' AND expires>?")
      .get(worker, clock());
    if (active) return null;
    const r = db
      .query(
        "SELECT * FROM jobs WHERE worker=? AND attempt<3 AND retry_at<=? AND (state='queued' OR (state='leased' AND expires<=?)) ORDER BY rowid LIMIT 1",
      )
      .get(worker, clock(), clock());
    if (!r) return null;
    db.query("UPDATE jobs SET state='leased',attempt=attempt+1,lease=?,expires=? WHERE id=?").run(
      randomUUID(),
      clock() + 60,
      r.id,
    );
    return job(row(r.id, worker));
  });
  function heartbeat(id, worker, input) {
    leased(id, worker, input);
    db.query('UPDATE jobs SET expires=? WHERE id=?').run(clock() + 60, id);
    return {expiresAt: clock() + 60, transfer: denyTransfer()};
  }
  const accept = db.transaction((id, worker, raw, headers) => {
    const r = row(id, worker),
      body = JSON.parse(raw),
      digest = workerDigest(raw);
    if (headers.digest !== digest) throw workerError(400, 'Result checksum mismatch');
    const expected = workerDigest(`firevault-worker-v1\n${id}\n${body.leaseId}\n${body.attempt}`);
    if (headers.idem !== expected) throw workerError(400, 'Invalid idempotency key');
    const prior = db
      .query('SELECT * FROM evidence WHERE idem=? AND worker=?')
      .get(expected, worker);
    if (prior) {
      if (prior.digest !== digest) throw workerError(409, 'Idempotency conflict');
      return {status: 'duplicate', resultSha256: digest};
    }
    leased(id, worker, body);
    validateWorkerReport(body, job(r));
    db.query('INSERT INTO evidence(job,worker,idem,digest,body,accepted) VALUES(?,?,?,?,?,?)').run(
      id,
      worker,
      expected,
      digest,
      raw,
      clock(),
    );
    db.query("UPDATE jobs SET state='accepted' WHERE id=?").run(id);
    return {status: 'accepted', resultSha256: digest};
  });
  function failure(id, worker, input) {
    if (!['local-hold', 'processing-failed', 'worker-error'].includes(input.code))
      throw workerError(422, 'Invalid failure code');
    const r = leased(id, worker, input);
    db.query('UPDATE jobs SET state=?,retry_at=? WHERE id=?').run(
      r.attempt >= 3 ? 'failed' : 'queued',
      clock() + 300,
      id,
    );
  }
  function evidence(id, worker) {
    row(id, worker);
    const r = db.query('SELECT * FROM evidence WHERE job=? AND worker=?').get(id, worker);
    if (!r) throw workerError(404, 'No accepted experimental evidence');
    return {
      status: 'experimental',
      canonical: false,
      approved: false,
      resultSha256: r.digest,
      acceptedAt: r.accepted,
      result: JSON.parse(r.body),
    };
  }
  return {
    enqueue,
    claim,
    heartbeat,
    accept,
    failure,
    evidence,
    spec: (id, worker) => JSON.parse(row(id, worker).spec),
    close: () => db.close(),
  };
}
