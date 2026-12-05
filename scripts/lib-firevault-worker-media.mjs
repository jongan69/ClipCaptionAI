import {open} from 'node:fs/promises';
import {workerError} from './lib-firevault-worker-pilot.mjs';
export function createWorkerMedia({gate, rate = 262144, clock = Date.now}) {
  const next = new Map();
  async function permit() {
    try {
      await gate();
      return {allowed: true, maxBytesPerSecond: rate, validUntil: Math.floor(clock() / 1000) + 5};
    } catch (error) {
      if (error.code !== 'network-held') throw error;
      return {allowed: false, maxBytesPerSecond: 0, validUntil: 0};
    }
  }
  async function serve({req, res, spec, file, authorize}) {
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
      res.writeHead(206, {
        'Content-Type': 'application/octet-stream',
        'Cache-Control': 'no-store',
        ETag: `"${spec.mediaSha256}"`,
        'Content-Length': length,
        'Content-Range': `bytes ${start}-${end}/${spec.mediaBytes}`,
        'Accept-Ranges': 'bytes',
      });
      res.end(bytes);
    } finally {
      await handle.close();
    }
  }
  return {permit, serve};
}
