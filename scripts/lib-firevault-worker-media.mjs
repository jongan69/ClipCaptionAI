import {open} from 'node:fs/promises';
import {workerError} from './lib-firevault-worker-pilot.mjs';
export function createWorkerMedia({gate, rate = 262144, clock = Date.now}) {
  const next = new Map();
  const permission = (allowed) => ({
    allowed,
    maxBytesPerSecond: allowed ? rate : 0,
    validUntil: allowed ? Math.floor(clock() / 1000) + 5 : 0,
  });
  async function permit() {
    if (gate.inspect) return permission((await gate.inspect()).allowed);
    try {
      await gate();
      return permission(true);
    } catch (error) {
      if (error.code !== 'network-held') throw error;
      return permission(false);
    }
  }
  async function serve({req, res, spec, file, authorize, audit}) {
    if (req.method !== 'GET') throw workerError(405, 'GET required');
    if (!(await permit()).allowed) throw workerError(423, 'Network transfer held');
    if (req.headers['if-match'] !== `"${spec.mediaSha256}"`)
      throw workerError(412, 'Source checksum precondition required');
    const range = /^bytes=(\d+)-(\d+)$/.exec(req.headers.range || '');
    if (!range) throw workerError(416, 'Explicit bounded range required');
    const start = Number(range[1]),
      end = Number(range[2]),
      length = end - start + 1;
    if (
      !Number.isSafeInteger(end) ||
      start < 0 ||
      length <= 0 ||
      length > 262144 ||
      end >= spec.mediaBytes
    )
      throw workerError(416, 'Range outside media bounds');
    const key = 'aggregate';
    if ((next.get(key) || 0) > clock()) throw workerError(429, 'Transfer rate limited');
    next.set(key, clock() + Math.ceil((length * 1000) / rate));
    const handle = await open(file, 'r');
    try {
      const before = await handle.stat();
      if (before.size !== spec.mediaBytes) throw workerError(409, 'Source size changed');
      const bytes = Buffer.alloc(length);
      const read = await handle.read(bytes, 0, length, start);
      const after = await handle.stat();
      if (
        read.bytesRead !== length ||
        before.mtimeMs !== after.mtimeMs ||
        before.ctimeMs !== after.ctimeMs
      )
        throw workerError(409, 'Source changed during transfer');
      await authorize();
      if (!(await permit()).allowed) throw workerError(423, 'Network transfer held');
      const event = audit?.begin({start, end, bytes: length});
      const completed = audit
        ? new Promise((resolve) => {
            res.once('finish', () => resolve('response-finished'));
            res.once('close', () =>
              resolve(res.writableFinished ? 'response-finished' : 'interrupted'),
            );
          })
        : null;
      res.writeHead(206, {
        'Content-Type': 'application/octet-stream',
        'Cache-Control': 'no-store',
        ETag: `"${spec.mediaSha256}"`,
        'Content-Length': length,
        'Content-Range': `bytes ${start}-${end}/${spec.mediaBytes}`,
        'Accept-Ranges': 'bytes',
      });
      res.end(bytes);
      if (completed) audit.finish(event, await completed);
    } finally {
      await handle.close();
    }
  }
  async function status() {
    const detail = gate.inspect ? await gate.inspect() : {measurement: null};
    const current = gate.inspect ? permission(detail.allowed) : await permit();
    return {
      ...detail,
      ...current,
      reason: current.allowed ? null : detail.reason || 'Network transfer held',
      responseEvidenceMeaning:
        'HTTP response completion is not proof of client receipt; the client must verify the full SHA-256',
    };
  }
  return {permit, serve, status};
}
