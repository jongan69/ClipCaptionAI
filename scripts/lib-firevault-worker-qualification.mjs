import {readFile, stat} from 'node:fs/promises';
import {workerError} from './lib-firevault-worker-pilot.mjs';
export const resourceSignature = (s) =>
  JSON.stringify([s.dev, s.ino, s.size, s.mtimeMs, s.ctimeMs]);
export function createWorkerQualification({configFile, media, store}) {
  return async ({req, res, url, worker, auth, send}) => {
    if (!url.pathname.startsWith('/api/worker/v1/qualification')) return false;
    if (req.method !== 'GET') throw workerError(405, 'Read-only qualification resource');
    if (!configFile) throw workerError(503, 'Qualification references not installed');
    const config = JSON.parse(await readFile(configFile, 'utf8'));
    if (url.pathname === '/api/worker/v1/qualification') {
      send(res, 200, config.manifest);
      return true;
    }
    const match = /^\/api\/worker\/v1\/qualification\/(model|audio)(\/evidence)?$/.exec(
      url.pathname,
    );
    if (!match) throw workerError(404, 'Unknown qualification resource');
    const resource = config.resources[match[1]];
    if (!resource) throw workerError(404, 'Qualification resource not prepared');
    const id = `qualification-${match[1]}-${resource.sha256}`;
    if (match[2]) {
      const after = Number(url.searchParams.get('after') || 0);
      if (!Number.isSafeInteger(after) || after < 0) throw workerError(400, 'Invalid event cursor');
      send(res, 200, store.rangeEvidence(id, worker, after));
      return true;
    }
    const authorize = async () => {
      if ((await auth(req)) !== worker) throw workerError(403, 'Worker changed');
      if (resourceSignature(await stat(resource.file)) !== resource.signature)
        throw workerError(409, 'Qualification resource changed; requalification required');
    };
    await authorize();
    await media.serve({
      req,
      res,
      file: resource.file,
      spec: {mediaBytes: resource.bytes, mediaSha256: resource.sha256},
      authorize,
      audit: {
        begin: (range) => store.beginRange(id, worker, null, range),
        finish: store.finishRange,
      },
    });
    return true;
  };
}
