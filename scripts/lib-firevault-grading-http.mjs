import path from 'node:path';
import {realpath, stat} from 'node:fs/promises';
const files = new Map([
  ['/grading/worker-qualification-client', 'firevault-qualification.py'],
  ['/grading/worker-qualification-reference', 'Worker-Qualification-Reference.json'],
  ['/grading/worker-production', 'Worker-Production-Handoff.md'],
  ['/grading/worker-quality-source', 'firevault-quality.rs'],
  ['/grading/exposure-summary', 'Exposure audit 2026-12-05/manifest.json'],
  ['/grading/exposure-recipes', 'Exposure audit 2026-12-05/recipes.jsonl'],
  ['/grading/worker-ca', 'worker-ca.pem'],
  ['/grading/worker-setup', 'Worker-Pilot-Setup.md'],
  ['/grading/resolve', 'FireVault-Resolve-v1.zip'],
  ['/grading/qualification-queue', 'qualification-queue.json'],
  ['/grading/workflow', 'GRADING-WORKFLOW.md'],
  ['/grading/review-template', 'review-record-template.json'],
  ['/grading/resolve-receipt', 'Resolve-v1/HOST-RECEIPT.json'],
  ['/grading/resolve-preview', 'Resolve-v1/Comparisons/04-side-by-side.mp4'],
  ['/grading/download', 'FireVault-Grading-v1.zip'],
  ['/grading/setup', 'START-HERE.txt'],
  ['/grading/manifest', 'manifest.json'],
]);
export async function gradingRoute({req, res, url, directory, stream, json}) {
  const name = files.get(url.pathname);
  if (!name || !directory) return false;
  if (!['GET', 'HEAD'].includes(req.method)) {
    json(res, 405, {ok: false, error: 'Grading downloads are read-only'});
    return true;
  }
  try {
    const root = await realpath(directory),
      file = await realpath(path.join(root, name));
    if (!file.startsWith(root + path.sep))
      throw new Error('Grading file escapes package directory');
    const info = await stat(file);
    if (!info.isFile()) throw new Error('Grading asset is not a file');
    res.setHeader('Content-Disposition', `attachment; filename="${path.basename(name)}"`);
    await stream(req, res, {file, info});
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    json(res, 404, {ok: false, error: 'Grading package is not installed on this host'});
  }
  return true;
}
