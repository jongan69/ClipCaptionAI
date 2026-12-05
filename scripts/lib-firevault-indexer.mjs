import {fairIndexOrder} from './lib-firevault-coverage.mjs';
import os from 'node:os';
import path from 'node:path';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {curateLibrary} from './lib-firevault-policy.mjs';
import {transcriptRanges, nextIndexRange, rangeSamples} from './lib-firevault-index-ranges.mjs';
export async function createIndexer({
  stateDirectory,
  catalog,
  frameJobs,
  probe,
  libraryPolicy,
  busy = () => false,
  load = () => os.loadavg()[0],
}) {
  const configFile = path.join(stateDirectory, 'indexing-policy.json'),
    stateFile = path.join(stateDirectory, 'indexing-state.json');
  let state = {deferred: {}, assets: {}};
  try {
    state = JSON.parse(await readFile(stateFile, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  state.assets ??= {};
  for (const [id, deferred] of Object.entries(state.deferred)) {
    if (deferred.reason === 'Long source needs explicit segmented indexing') {
      state.assets[id] = {identity: deferred.identity, duration: deferred.duration};
      delete state.deferred[id];
    }
  }
  let running = false,
    status = {phase: 'waiting', message: 'Checking background indexing policy', assetId: null};
  async function save() {
    await writeFile(stateFile + '.tmp', JSON.stringify(state));
    await rename(stateFile + '.tmp', stateFile);
  }
  async function next() {
    let policy;
    try {
      policy = JSON.parse(await readFile(configFile, 'utf8'));
    } catch (error) {
      if (error.code === 'ENOENT') {
        status = {phase: 'disabled', message: 'No indexing policy configured', assetId: null};
        return;
      }
      throw error;
    }
    if (!policy.enabled) {
      status = {phase: 'paused', message: 'Paused by indexing policy', assetId: null};
      return;
    }
    if (
      !Number.isInteger(policy.maxAssetsPerDay) ||
      policy.maxAssetsPerDay < 1 ||
      policy.maxAssetsPerDay > 1440 ||
      !Number.isInteger(policy.sampleCount) ||
      policy.sampleCount < 4 ||
      policy.sampleCount > 24 ||
      !Number.isFinite(policy.maxDurationSeconds) ||
      policy.maxDurationSeconds < 1 ||
      policy.maxDurationSeconds > 1800 ||
      (policy.scope !== undefined && !['intake', 'curated'].includes(policy.scope))
    )
      throw new Error('Invalid bounded indexing policy');
    const jobs = frameJobs.list();
    let recovered = false;
    for (const [id, deferred] of Object.entries(state.deferred)) {
      if (
        jobs.some(
          (job) =>
            job.assetId === id &&
            job.identity === deferred.identity &&
            job.status === 'ready' &&
            ['ready', 'no-audio'].includes(job.report?.transcript?.status) &&
            Date.parse(job.completedAt) > Date.parse(deferred.at || '1970-01-01T00:00:00Z'),
        )
      ) {
        delete state.deferred[id];
        recovered = true;
      }
    }
    if (recovered) await save();
    if (busy() || load() > 4) {
      status = {phase: 'waiting', message: 'Waiting for render/CPU capacity', assetId: null};
      return;
    }
    if (jobs.some((job) => ['queued', 'running'].includes(job.status))) {
      status = {
        phase: 'waiting',
        message: 'Serial frame/transcription job in progress',
        assetId: null,
      };
      return;
    }
    const today = new Date().toISOString().slice(0, 10);
    if (jobs.filter((j) => j.createdAt.startsWith(today)).length >= policy.maxAssetsPerDay) {
      status = {
        phase: 'budget',
        message: 'Daily job budget reached; resumes next UTC day',
        assetId: null,
      };
      return;
    }
    const candidates = curateLibrary(catalog.all(), libraryPolicy).items.filter(
      (asset) =>
        !asset.offline &&
        (policy.scope === 'curated' ||
          /^Episodes\/[^/]+\/Finals$/.test(asset.folder) ||
          /^FireVault\/(Imports|Uploads)$/.test(asset.folder)),
    );
    const asset = fairIndexOrder(candidates, jobs, policy.priorityAssetId).find((item) => {
      const identity = reviewIdentity(item);
      if (state.deferred[item.id]?.identity === identity) return false;
      const progress =
        state.assets[item.id] ??
        jobs.find(
          (job) =>
            job.assetId === item.id &&
            job.identity === identity &&
            job.status === 'ready' &&
            job.report?.duration,
        )?.report;
      if (!progress || progress.identity !== identity) return true;
      return (
        nextIndexRange(
          transcriptRanges(jobs, item.id, identity, progress.duration),
          progress.duration,
          policy.maxDurationSeconds,
        ) !== null
      );
    });
    if (!asset) {
      status = {
        phase: 'caught-up',
        message:
          'Eligible sources transcribed or deferred; visual descriptions remain a separate coverage lane',
        assetId: null,
      };
      return;
    }
    status = {phase: 'probing', message: 'Checking source duration', assetId: asset.id};
    const identity = reviewIdentity(asset);
    try {
      const source = await catalog.resolve(asset.id);
      const progress = state.assets[asset.id];
      const duration =
        progress?.identity === identity ? progress.duration : await probe(source.file);
      state.assets[asset.id] = {identity, duration};
      await save();
      const range = nextIndexRange(
        transcriptRanges(jobs, asset.id, identity, duration),
        duration,
        policy.maxDurationSeconds,
      );
      if (!range) return;
      const failed = jobs.find(
        (job) =>
          job.assetId === asset.id &&
          job.identity === identity &&
          job.transcribe &&
          (job.status === 'failed' || job.report?.transcript?.status === 'failed') &&
          (!job.range || (job.range.start <= range.start && job.range.end > range.start)),
      );
      if (failed) throw new Error(`Indexing range needs retry after failed job ${failed.id}`);
      const times = rangeSamples(range, policy.sampleCount);
      await frameJobs.add({
        assetId: asset.id,
        identity,
        times,
        range,
        fullResolution: false,
        transcribe: true,
        requestId: randomUUID(),
      });
      status = {
        phase: 'queued',
        message: `Frames and transcription queued for ${range.start.toFixed(1)}–${range.end.toFixed(1)} seconds`,
        assetId: asset.id,
      };
    } catch (error) {
      state.deferred[asset.id] = {identity, reason: error.message, at: new Date().toISOString()};
      await save();
      throw error;
    }
  }
  async function tick() {
    if (running) return;
    running = true;
    try {
      await next();
    } catch (error) {
      status = {phase: 'error', message: error.message, assetId: status.assetId};
    } finally {
      running = false;
    }
  }
  return {
    tick,
    read: () => ({
      ...status,
      deferredAssets: Object.keys(state.deferred).length,
      deferred: Object.entries(state.deferred)
        .slice(0, 100)
        .map(([assetId, detail]) => ({assetId, ...detail})),
    }),
  };
}
