import os from 'node:os';
import path from 'node:path';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {describeLocalFrame, localVisionModel} from './ai-provider.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {curateLibrary} from './lib-firevault-policy.mjs';

const exec = promisify(execFile);
export async function visualCapacity() {
  if (os.loadavg()[0] > 4) return 'Waiting for CPU capacity';
  if (process.platform === 'darwin') {
    const {stdout} = await exec('/usr/sbin/sysctl', ['vm.swapusage']);
    const used = /used = ([\d.]+)M/.exec(stdout);
    if (!used) throw new Error('Cannot determine swap pressure');
    if (Number(used[1]) > 5120) return 'Waiting for swap pressure to fall';
  }
  return null;
}

async function readJson(file, fallback) {
  try {
    return JSON.parse(await readFile(file, 'utf8'));
  } catch (error) {
    if (error.code === 'ENOENT') return fallback;
    throw error;
  }
}

// Version this prompt contract when changing model or description semantics.
export const visualContract = 'visible-frame-v1';
function frameKey(job, frame) {
  return createHash('sha256')
    .update(
      JSON.stringify([
        visualContract,
        localVisionModel.digest,
        job.assetId,
        job.identity,
        frame.seconds,
      ]),
    )
    .digest('hex')
    .slice(0, 32);
}

export async function createVisualIndexer({
  stateDirectory,
  catalog,
  frameJobs,
  moments,
  libraryPolicy,
  busy = () => false,
  capacity = visualCapacity,
  describe = describeLocalFrame,
}) {
  const file = path.join(stateDirectory, 'visual-indexing-state.json');
  const policyFile = path.join(stateDirectory, 'visual-indexing-policy.json');
  const state = await readJson(file, {frames: {}});
  if (!state.frames || typeof state.frames !== 'object' || Array.isArray(state.frames))
    throw new Error('Invalid visual indexing state');
  for (const row of Object.values(state.frames)) {
    if (row.status === 'running') {
      row.status = 'failed';
      row.error = 'Interrupted description; retry deferred to avoid duplicate work';
    }
  }
  let running = false;
  let status = {phase: 'waiting', message: 'Checking visual indexing policy'};
  async function save() {
    await writeFile(file + '.tmp', JSON.stringify(state));
    await rename(file + '.tmp', file);
  }
  function candidate(jobs) {
    const assets = new Map(
      curateLibrary(catalog.all(), libraryPolicy).items.map((asset) => [asset.id, asset]),
    );
    const attempts = new Map();
    for (const row of Object.values(state.frames))
      attempts.set(row.assetId, (attempts.get(row.assetId) || 0) + 1);
    const ordered = [...jobs].sort(
      (a, b) =>
        (attempts.get(a.assetId) || 0) - (attempts.get(b.assetId) || 0) ||
        (b.createdAt || '').localeCompare(a.createdAt || ''),
    );
    for (const job of ordered) {
      const asset = assets.get(job.assetId);
      if (
        job.status !== 'ready' ||
        !asset ||
        asset.offline ||
        reviewIdentity(asset) !== job.identity
      )
        continue;
      for (const frame of job.report.frames) {
        const key = frameKey(job, frame),
          previous = state.frames[key];
        if (previous?.status === 'ready' || previous?.attempts >= 2) continue;
        if (previous && Date.now() - Date.parse(previous.at) < 86400000) continue;
        return {job, frame, key};
      }
    }
    return null;
  }
  async function processFrame({job, frame, key}) {
    state.frames[key] = {
      status: 'running',
      attempts: (state.frames[key]?.attempts || 0) + 1,
      at: new Date().toISOString(),
      assetId: job.assetId,
      seconds: frame.seconds,
    };
    await save();
    status = {phase: 'describing', message: 'Describing one source frame', assetId: job.assetId};
    try {
      const image = await frameJobs.artifact(job.id, path.basename(frame.preview));
      const description = await describe(await readFile(image));
      await moments.suggest({
        id: key,
        assetId: job.assetId,
        identity: job.identity,
        start: frame.seconds,
        end: Math.min(job.report.duration, frame.seconds + 0.1),
        summary:
          description.summary +
          (description.uncertainty ? ` Uncertain: ${description.uncertainty}` : ''),
        tags: description.tags,
        people: [],
        location: '',
        storyRole: 'unassigned',
        evidenceKind: 'ai-visual-suggestion',
        evidenceReference: frame.preview,
        confirmed: false,
        revision: 0,
      });
      state.frames[key] = {
        ...state.frames[key],
        status: 'ready',
        model: description.model,
        digest: description.digest,
        contract: visualContract,
      };
      status = {phase: 'waiting', message: 'Frame description saved for review'};
    } catch (error) {
      state.frames[key] = {...state.frames[key], status: 'failed', error: error.message};
      throw error;
    } finally {
      await save();
    }
  }
  async function next() {
    const policy = await readJson(policyFile, null);
    if (!policy?.enabled) {
      status = {phase: 'disabled', message: 'Visual indexing not enabled'};
      return;
    }
    if (
      policy.qualifiedDigest !== localVisionModel.digest ||
      policy.contract !== visualContract ||
      !Number.isInteger(policy.maxFramesPerDay) ||
      policy.maxFramesPerDay < 1 ||
      policy.maxFramesPerDay > 1440
    )
      throw new Error('Visual policy requires a qualified model and bounded daily budget');
    const jobs = frameJobs.list();
    const waiting = busy() || jobs.some((job) => ['queued', 'running'].includes(job.status));
    const reason = waiting ? 'Waiting for the active media worker' : await capacity();
    if (reason) {
      status = {phase: 'waiting', message: reason};
      return;
    }
    const today = new Date().toISOString().slice(0, 10);
    if (
      Object.values(state.frames).filter((row) => row.at.startsWith(today)).length >=
      policy.maxFramesPerDay
    ) {
      status = {phase: 'budget', message: 'Daily visual frame budget reached'};
      return;
    }
    const selected = candidate(jobs);
    if (!selected) {
      status = {
        phase: 'waiting',
        message: 'No eligible sampled frames; check failures and coverage',
      };
      return;
    }
    await processFrame(selected);
  }
  return {
    busy: () => running,
    read: () => ({
      ...status,
      describedFrames: Object.values(state.frames).filter((row) => row.status === 'ready').length,
      failedFrames: Object.values(state.frames).filter((row) => row.status === 'failed').length,
      failures: Object.values(state.frames)
        .filter((row) => row.status === 'failed')
        .slice(-20)
        .map(({assetId, seconds, attempts, error}) => ({assetId, seconds, attempts, error})),
    }),
    tick: async () => {
      if (running) return;
      running = true;
      try {
        await next();
      } catch (error) {
        status = {phase: 'error', message: error.message};
      } finally {
        running = false;
      }
    },
  };
}
