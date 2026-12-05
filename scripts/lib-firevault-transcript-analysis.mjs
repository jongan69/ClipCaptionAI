import path from 'node:path';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {analyzeLocalTranscript} from './ai-provider.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {transcriptPassages} from './lib-firevault-transcript-search.mjs';
import {visualCapacity} from './lib-firevault-visual-indexer.mjs';
export const transcriptKey = (assetId, identity, p) =>
  createHash('sha256')
    .update(JSON.stringify([assetId, identity, p.start, p.end, p.summary, 'speech-topics-v1']))
    .digest('hex');
export async function createTranscriptAnalysis({
  stateDirectory,
  catalog,
  frameJobs,
  busy = () => false,
  capacity = visualCapacity,
  analyze = analyzeLocalTranscript,
  now = () => Date.now(),
}) {
  const file = path.join(stateDirectory, 'transcript-analysis.json');
  let state = {version: 1, passages: {}};
  try {
    state = JSON.parse(await readFile(file, 'utf8'));
  } catch (e) {
    if (e.code !== 'ENOENT') throw e;
  }
  if (state.version !== 1 || !state.passages || Array.isArray(state.passages))
    throw new Error('Invalid transcript analysis state');
  for (const row of Object.values(state.passages))
    if (row.status === 'running') {
      row.status = 'failed';
      row.error = 'Interrupted analysis; inspect before retry';
    }
  let running = false,
    status = {phase: 'waiting', message: 'Waiting for transcript analysis capacity'};
  async function save() {
    await writeFile(file + '.tmp', JSON.stringify(state));
    await rename(file + '.tmp', file);
  }
  async function tick() {
    if (running) return;
    running = true;
    try {
      if (busy()) {
        status = {phase: 'waiting', message: 'Waiting for media workers'};
        return;
      }
      const blocked = await capacity();
      if (blocked) {
        status = {phase: 'waiting', message: blocked};
        return;
      }
      const today = new Date(now()).toISOString().slice(0, 10);
      if (Object.values(state.passages).filter((r) => r.at.startsWith(today)).length >= 1440) {
        status = {phase: 'budget', message: 'Daily local analysis limit reached (1440 passages)'};
        return;
      }
      const assets = new Map(
        catalog
          .all()
          .filter((a) => !a.offline)
          .map((a) => [a.id, a]),
      );
      let next;
      const retryAssets = new Set(
        Object.values(state.passages)
          .filter(
            (row) =>
              row.status === 'failed' &&
              (row.attempts ?? 1) < 2 &&
              now() - Date.parse(row.at) > 300000,
          )
          .map((row) => row.assetId),
      );
      const jobs = frameJobs
        .list()
        .slice()
        .reverse()
        .sort((a, b) => Number(retryAssets.has(b.assetId)) - Number(retryAssets.has(a.assetId)));
      for (const job of jobs) {
        const asset = assets.get(job.assetId);
        if (
          !asset ||
          reviewIdentity(asset) !== job.identity ||
          job.status !== 'ready' ||
          job.report?.transcript?.status !== 'ready'
        )
          continue;
        for (const p of transcriptPassages(job.report.transcript.segments, job.report.duration)) {
          const key = transcriptKey(asset.id, job.identity, p);
          if (
            p.summary.length >= 20 &&
            p.summary.length <= 4000 &&
            (!state.passages[key] ||
              (state.passages[key].status === 'failed' &&
                (state.passages[key].attempts ?? 1) < 2 &&
                now() - Date.parse(state.passages[key].at) > 300000))
          ) {
            next = {key, p, asset, identity: job.identity};
            break;
          }
        }
        if (next) break;
      }
      if (!next) {
        status = {
          phase: 'caught-up',
          message: 'Available speech passages analyzed or explicitly failed',
        };
        return;
      }
      const {key, p, asset, identity} = next;
      state.passages[key] = {
        attempts: (state.passages[key]?.attempts ?? (state.passages[key] ? 1 : 0)) + 1,
        status: 'running',
        assetId: asset.id,
        identity,
        start: p.start,
        end: p.end,
        at: new Date(now()).toISOString(),
      };
      await save();
      status = {phase: 'analyzing', message: 'Analyzing one speech passage', assetId: asset.id};
      try {
        const analysis = await analyze(p.summary);
        const current = (await catalog.resolve(asset.id)).asset;
        if (reviewIdentity(current) !== identity) throw new Error('Source changed during analysis');
        state.passages[key] = {...state.passages[key], status: 'ready', analysis};
        status = {phase: 'waiting', message: 'Speech topic and verbatim evidence saved'};
      } catch (e) {
        state.passages[key] = {...state.passages[key], status: 'failed', error: e.message};
        status = {phase: 'error', message: e.message};
      }
      await save();
    } catch (e) {
      status = {phase: 'error', message: e.message};
    } finally {
      running = false;
    }
  }
  return {
    tick,
    busy: () => running,
    lookup: (assetId, identity, p) =>
      state.passages[transcriptKey(assetId, identity, p)]?.analysis ?? null,
    read: () => ({
      ...status,
      ready: Object.values(state.passages).filter((r) => r.status === 'ready').length,
      failed: Object.values(state.passages).filter((r) => r.status === 'failed').length,
    }),
  };
}
