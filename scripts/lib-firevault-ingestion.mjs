import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {execFile} from 'node:child_process';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {readSourceEvidence} from './lib-firevault-source-profile.mjs';
const binary = fileURLToPath(
  new URL('../rust/firevault/target/release/firevault-ingestion', import.meta.url),
);
function worker(input) {
  return new Promise((resolve, reject) => {
    const child = execFile(
      binary,
      [],
      {timeout: 10000, maxBuffer: 32 * 1024 * 1024},
      (error, stdout, stderr) => {
        if (error) return reject(new Error(stderr.trim() || error.message));
        try {
          resolve(JSON.parse(stdout));
        } catch (problem) {
          reject(problem);
        }
      },
    );
    child.stdin.on('error', reject);
    child.stdin.end(JSON.stringify(input));
  });
}
export function createIngestion({stateDirectory, catalog, frameJobs}) {
  const state = path.join(stateDirectory, 'ingestion.json');
  async function read(query = '', offset = 0, source = '') {
    const saved = await worker({state});
    const sourceEvidence = await readSourceEvidence(stateDirectory);
    const jobs = frameJobs.list();
    const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
    const items = catalog
      .all()
      .map((asset) => {
        const identity = reviewIdentity(asset),
          record = saved.records[asset.id] ?? null;
        const stale = Boolean(record && record.identity !== identity);
        const current = jobs.filter((job) => job.assetId === asset.id && job.identity === identity);
        return {
          id: asset.id,
          name: asset.name,
          folder: asset.folder,
          modified: asset.modified,
          identity,
          offline: Boolean(asset.offline),
          record,
          stale,
          sourceEvidence: sourceEvidence[asset.id]
            ? {
                ...sourceEvidence[asset.id],
                stale:
                  sourceEvidence[asset.id].identity !== identity ||
                  sourceEvidence[asset.id].status === 'source-changed',
              }
            : null,
          progress: {
            metadata: !record || stale ? 'needs-review' : 'recorded',
            color:
              !record || stale || record.cameraProfile === 'unknown'
                ? 'profile-needed'
                : 'profile-recorded-transform-not-applied',
            frames: current.some((j) => j.status === 'ready')
              ? 'sampled'
              : current.some((j) => j.status === 'running' || j.status === 'queued')
                ? 'processing'
                : 'not-indexed',
            speech: current.some((j) => j.report?.transcript?.status === 'ready')
              ? 'partially-or-fully-transcribed'
              : 'not-transcribed',
          },
        };
      })
      .filter(
        (row) =>
          !source ||
          (row.sourceEvidence &&
            !row.sourceEvidence.stale &&
            row.sourceEvidence.sourceHint === source),
      )
      .filter((row) =>
        terms.every((term) =>
          `${row.name} ${row.folder} ${!row.stale && row.record ? JSON.stringify(row.record) : ''} ${row.sourceEvidence && !row.sourceEvidence.stale ? JSON.stringify(row.sourceEvidence) : ''}`
            .toLowerCase()
            .includes(term),
        ),
      )
      .sort((a, b) => b.modified - a.modified);
    return {
      items: items.slice(offset, offset + 24),
      total: items.length,
      offset,
      sources: [
        ...new Set(
          Object.values(sourceEvidence)
            .map((row) => row.sourceHint)
            .filter(Boolean),
        ),
      ].sort(),
      warning:
        'Shoot participants are context, not confirmed appearances. Color profiles are declarations; no transform is applied.',
    };
  }
  async function update(input) {
    if (!Array.isArray(input.records) || input.records.length < 1 || input.records.length > 24)
      throw new Error('Select 1–24 assets.');
    for (const record of input.records) {
      const {asset} = await catalog.resolve(record.assetId);
      if (reviewIdentity(asset) !== record.identity)
        throw new Error('Source changed; reload before labeling.');
    }
    await worker({state, records: input.records});
    return {updated: input.records.length};
  }
  return {read, update};
}
