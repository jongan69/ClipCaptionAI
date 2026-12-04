import os from 'node:os';
import path from 'node:path';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {curateLibrary} from './lib-firevault-policy.mjs';
export async function createIndexer({
  stateDirectory,
  catalog,
  frameJobs,
  probe,
  libraryPolicy,
  busy = () => false,
}) {
  const configFile = path.join(stateDirectory, 'indexing-policy.json'),
    stateFile = path.join(stateDirectory, 'indexing-state.json');
  let state = {deferred: {}};
  try {
    state = JSON.parse(await readFile(stateFile, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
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
      policy.maxAssetsPerDay > 24 ||
      !Number.isInteger(policy.sampleCount) ||
      policy.sampleCount < 4 ||
      policy.sampleCount > 24 ||
      !Number.isFinite(policy.maxDurationSeconds) ||
      policy.maxDurationSeconds < 1 ||
      policy.maxDurationSeconds > 1800
    )
      throw new Error('Invalid bounded indexing policy');
    if (busy() || os.loadavg()[0] > 4) {
      status = {phase: 'waiting', message: 'Waiting for render/CPU capacity', assetId: null};
      return;
    }
    const jobs = frameJobs.list();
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
        message: 'Daily asset budget reached; resumes next UTC day',
        assetId: null,
      };
      return;
    }
    const candidates = curateLibrary(catalog.all(), libraryPolicy).items.filter(
      (asset) =>
        !asset.offline &&
        (/^Episodes\/[^/]+\/Finals$/.test(asset.folder) ||
          /^FireVault\/(Imports|Uploads)$/.test(asset.folder)),
    );
    candidates.sort(
      (a, b) =>
        Number(b.id === policy.priorityAssetId) - Number(a.id === policy.priorityAssetId) ||
        (b.ingestedAt || '').localeCompare(a.ingestedAt || '') ||
        b.modified - a.modified,
    );
    const asset = candidates.find((item) => {
      const identity = reviewIdentity(item);
      return (
        !jobs.some(
          (job) => job.assetId === item.id && job.identity === identity && job.transcribe,
        ) && state.deferred[item.id]?.identity !== identity
      );
    });
    if (!asset) {
      status = {
        phase: 'caught-up',
        message:
          'Eligible episode cuts and intake files processed or deferred; raw archive coverage remains incomplete',
        assetId: null,
      };
      return;
    }
    status = {phase: 'probing', message: 'Checking source duration', assetId: asset.id};
    const identity = reviewIdentity(asset);
    try {
      const source = await catalog.resolve(asset.id);
      const duration = await probe(source.file);
      if (duration > policy.maxDurationSeconds) {
        state.deferred[asset.id] = {
          identity,
          reason: 'Long source needs explicit segmented indexing',
          duration,
        };
        await save();
        status = {
          phase: 'deferred',
          message: 'Long source retained for segmented processing',
          assetId: asset.id,
        };
        return;
      }
      const times = Array.from(
        {length: policy.sampleCount},
        (_, i) => Math.round((((duration - 0.05) * (i + 0.5)) / policy.sampleCount) * 1000) / 1000,
      );
      await frameJobs.add({
        assetId: asset.id,
        identity,
        times,
        fullResolution: false,
        transcribe: true,
        requestId: randomUUID(),
      });
      status = {
        phase: 'queued',
        message: 'Chronological frames and local transcription queued',
        assetId: asset.id,
      };
    } catch (error) {
      state.deferred[asset.id] = {identity, reason: error.message};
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
