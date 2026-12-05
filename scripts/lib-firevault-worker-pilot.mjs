import {
  canonicalQuality,
  canonicalQualityVersion,
  validateTranscript,
} from './lib-firevault-worker-contracts.mjs';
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
  if (job.task === 'transcribe') {
    validateTranscript(body, job);
    return;
  }
  validateQualityShape(body, job);
  validateSamples(body.payload);
  if (job.processingVersion === canonicalQualityVersion) canonicalQuality(body.payload);
}
function validateQualityShape(body, job) {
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
}
function validateSamples(p) {
  let previous = -1;
  for (const s of p.samples) {
    if (
      !Number.isFinite(s.seconds) ||
      s.seconds < previous ||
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
      idem TEXT UNIQUE NOT NULL, digest TEXT NOT NULL, body TEXT NOT NULL, accepted INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS projections(job TEXT PRIMARY KEY, state TEXT NOT NULL DEFAULT 'pending', error TEXT);
    CREATE TABLE IF NOT EXISTS workers(id TEXT PRIMARY KEY, seen INTEGER NOT NULL, capabilities TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS holds(asset TEXT PRIMARY KEY, reason TEXT NOT NULL, at INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS media_events(id INTEGER PRIMARY KEY,resource TEXT NOT NULL,worker TEXT NOT NULL,
      lease TEXT,attempt INTEGER,start INTEGER NOT NULL,end INTEGER NOT NULL,bytes INTEGER NOT NULL,
      state TEXT NOT NULL,at INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS media_events_resource ON media_events(resource,worker,id);
    CREATE TABLE IF NOT EXISTS fingerprints(asset TEXT PRIMARY KEY, signature TEXT NOT NULL, digest TEXT NOT NULL);`);
  if (
    !db
      .query('PRAGMA table_info(jobs)')
      .all()
      .some((c) => c.name === 'failures')
  )
    db.exec('ALTER TABLE jobs ADD COLUMN failures INTEGER NOT NULL DEFAULT 0');
  if (
    !db
      .query('PRAGMA table_info(jobs)')
      .all()
      .some((c) => c.name === 'priority')
  )
    db.exec('ALTER TABLE jobs ADD COLUMN priority INTEGER NOT NULL DEFAULT 0');
  function enqueue(spec, worker, priority = 0) {
    if (!Number.isInteger(priority) || priority < 0 || priority > 100)
      throw workerError(422, 'Invalid job priority');
    const key = workerDigest(
      JSON.stringify([spec.assetId, spec.identity, spec.task, spec.processingVersion]),
    );
    db.query(
      'INSERT OR IGNORE INTO jobs(id,worker,spec,state,processing_key,priority) VALUES(?,?,?,?,?,?)',
    ).run(spec.jobId, worker, JSON.stringify(spec), 'queued', key, priority);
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
  const claim = db.transaction((worker, capabilities = null) => {
    db.query(
      "UPDATE jobs SET failures=failures+1,state=CASE WHEN failures>=2 THEN 'failed' ELSE 'queued' END WHERE state='leased' AND expires<=?",
    ).run(clock());
    const active = db
      .query("SELECT * FROM jobs WHERE worker=? AND state='leased' AND expires>?")
      .get(worker, clock());
    if (active) return null;
    const candidates = db
      .query(
        "SELECT * FROM jobs WHERE worker=? AND failures<3 AND retry_at<=? AND (state='queued' OR (state='leased' AND expires<=?)) ORDER BY priority DESC,rowid LIMIT 100",
      )
      .all(worker, clock(), clock());
    const r = candidates.find((row) => {
      const spec = JSON.parse(row.spec);
      return !capabilities || capabilities[spec.task] === spec.processingVersion;
    });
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
    if (body.processingVersion === canonicalQualityVersion || body.task === 'transcribe')
      db.query('INSERT INTO projections(job) VALUES(?)').run(id);
    return {status: 'accepted', resultSha256: digest};
  });
  function failure(id, worker, input) {
    if (!['local-hold', 'processing-failed', 'worker-error'].includes(input.code))
      throw workerError(422, 'Invalid failure code');
    const r = leased(id, worker, input);
    const failures = r.failures + (input.code === 'local-hold' ? 0 : 1);
    db.query('UPDATE jobs SET state=?,retry_at=?,failures=? WHERE id=?').run(
      failures >= 3 ? 'failed' : 'queued',
      clock() + 300,
      failures,
      id,
    );
  }
  function evidence(id, worker) {
    row(id, worker);
    const r = db.query('SELECT * FROM evidence WHERE job=? AND worker=?').get(id, worker);
    if (!r) throw workerError(404, 'No accepted experimental evidence');
    return {
      status:
        db.query('SELECT state FROM projections WHERE job=?').get(id)?.state || 'experimental',
      canonical:
        db.query('SELECT state FROM projections WHERE job=?').get(id)?.state === 'projected',
      approved: false,
      resultSha256: r.digest,
      acceptedAt: r.accepted,
      result: JSON.parse(r.body),
    };
  }
  return {
    beginRange: (resource, worker, lease, range) =>
      Number(
        db
          .query(
            "INSERT INTO media_events(resource,worker,lease,attempt,start,end,bytes,state,at) VALUES(?,?,?,?,?,?,?,'started',?)",
          )
          .run(
            resource,
            worker,
            lease?.leaseId ?? null,
            lease?.attempt ?? null,
            range.start,
            range.end,
            range.bytes,
            clock(),
          ).lastInsertRowid,
      ),
    finishRange: (id, state) => {
      if (!['response-finished', 'interrupted'].includes(state))
        throw workerError(422, 'Invalid response event');
      db.query('UPDATE media_events SET state=? WHERE id=?').run(state, id);
    },
    rangeEvidence: (resource, worker, after = 0) => ({
      events: db
        .query(
          'SELECT id,lease,attempt,start,end,bytes,state,at FROM media_events WHERE resource=? AND worker=? AND id>? ORDER BY id LIMIT 500',
        )
        .all(resource, worker, after),
      counts: db
        .query(
          'SELECT state,count(*) AS count,sum(bytes) AS requestedBytes FROM media_events WHERE resource=? AND worker=? GROUP BY state',
        )
        .all(resource, worker),
      limitation:
        'response-finished means server HTTP response completed, not client receipt; resume requires Windows partial-file and final-hash evidence',
    }),
    jobState: (id, worker) => {
      const r = row(id, worker);
      return {
        jobId: id,
        state: r.state,
        attempt: r.attempt,
        expiresAt: r.expires,
        priority: r.priority,
        eligibleQueuePosition:
          r.state === 'queued' && r.retry_at <= clock()
            ? 1 +
              db
                .query(
                  "SELECT count(*) AS n FROM jobs WHERE worker=? AND state='queued' AND failures<3 AND retry_at<=? AND (priority>? OR (priority=? AND rowid<(SELECT rowid FROM jobs WHERE id=?)))",
                )
                .get(worker, clock(), r.priority, r.priority, id).n
            : null,
      };
    },
    delegated: (asset, identity, task, version) =>
      Boolean(
        db
          .query(
            "SELECT jobs.id FROM jobs JOIN workers ON workers.id=jobs.worker WHERE processing_key=? AND jobs.state IN ('queued','leased') AND workers.seen>?",
          )
          .get(workerDigest(JSON.stringify([asset, identity, task, version])), clock() - 120),
      ),
    fingerprint: (asset) =>
      db.query('SELECT signature AS key,digest FROM fingerprints WHERE asset=?').get(asset),
    remember: (asset, key, digest) =>
      db
        .query(
          'INSERT INTO fingerprints(asset,signature,digest) VALUES(?,?,?) ON CONFLICT(asset) DO UPDATE SET signature=excluded.signature,digest=excluded.digest',
        )
        .run(asset, key, digest),
    enqueue,
    claim,
    heartbeat,
    accept,
    failure,
    evidence,
    spec: (id, worker) => JSON.parse(row(id, worker).spec),
    close: () => db.close(),
    assertLease: (id, worker, input) => job(leased(id, worker, input)),
    seen: (worker, capabilities) =>
      db
        .query(
          'INSERT INTO workers(id,seen,capabilities) VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET seen=excluded.seen,capabilities=excluded.capabilities',
        )
        .run(worker, clock(), JSON.stringify(capabilities)),
    touch: (worker) => db.query('UPDATE workers SET seen=? WHERE id=?').run(clock(), worker),
    has: (asset, identity, task, version) =>
      Boolean(
        db
          .query('SELECT id FROM jobs WHERE processing_key=?')
          .get(workerDigest(JSON.stringify([asset, identity, task, version]))),
      ),
    hold: (asset, reason) =>
      db
        .query(
          'INSERT INTO holds(asset,reason,at) VALUES(?,?,?) ON CONFLICT(asset) DO UPDATE SET reason=excluded.reason,at=excluded.at',
        )
        .run(asset, reason, clock()),
    clearHold: (asset) => db.query('DELETE FROM holds WHERE asset=?').run(asset),
    projections: () =>
      db
        .query(
          "SELECT evidence.* FROM evidence JOIN projections ON evidence.job=projections.job WHERE projections.state='pending' LIMIT 10",
        )
        .all(),
    projected: (id, error = null, blocked = false) =>
      db
        .query('UPDATE projections SET state=?,error=? WHERE job=?')
        .run(blocked ? 'blocked' : error ? 'pending' : 'projected', error, id),
    summary: () => ({
      workers: db
        .query('SELECT * FROM workers')
        .all()
        .map((w) => ({
          ...w,
          online: clock() - w.seen < 120,
          capabilities: JSON.parse(w.capabilities),
        })),
      counts: db.query('SELECT state,count(*) AS count FROM jobs GROUP BY state').all(),
      holds: db.query('SELECT * FROM holds ORDER BY at DESC LIMIT 100').all(),
      projectionErrors: db
        .query('SELECT job,state,error FROM projections WHERE error IS NOT NULL LIMIT 100')
        .all(),
      projectionCounts: db
        .query('SELECT state,count(*) AS count FROM projections GROUP BY state')
        .all(),
      jobs: db
        .query('SELECT id,state,attempt,expires,spec FROM jobs ORDER BY rowid DESC LIMIT 100')
        .all()
        .map((r) => ({...r, spec: JSON.parse(r.spec)})),
    }),
  };
}
