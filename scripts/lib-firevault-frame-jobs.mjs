import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {mkdir, readFile, writeFile, rename, statfs, realpath} from 'node:fs/promises';
import {spawn} from 'node:child_process';
import {reviewIdentity} from './lib-firevault-review.mjs';
const binary = fileURLToPath(
  new URL('../rust/firevault/target/release/firevault-frames', import.meta.url),
);
export async function createFrameJobs({directory, catalog, busy = () => false, onReady}) {
  await catalog.online();
  await mkdir(directory, {recursive: true});
  const file = path.join(directory, 'jobs.json');
  let jobs = [];
  let running = false;
  try {
    jobs = JSON.parse(await readFile(file, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  for (const job of jobs)
    if (job.status === 'running') {
      job.status = 'failed';
      job.error = 'Interrupted by restart. Source retained; submit a new request ID to retry.';
    }
  let saving = Promise.resolve();
  function save() {
    const content = JSON.stringify(jobs);
    const task = saving
      .catch(() => {})
      .then(async () => {
        await catalog.online();
        await writeFile(file + '.tmp', content);
        await rename(file + '.tmp', file);
      });
    saving = task;
    return task;
  }
  await save();
  function worker(job, source, output) {
    const cached = jobs.find(
      (previous) =>
        previous.assetId === job.assetId &&
        previous.identity === job.identity &&
        previous.status === 'ready' &&
        previous.report?.sourceFingerprint,
    );
    return new Promise((resolve, reject) => {
      const child = spawn(binary, [], {detached: true, stdio: ['pipe', 'pipe', 'pipe']});
      let result = '',
        failure = '';
      const kill = () => {
        try {
          process.kill(-child.pid, 'SIGTERM');
        } catch (error) {
          if (error.code !== 'ESRCH') failure = error.message;
        }
      };
      const timer = setTimeout(
        () => {
          failure = 'Frame extraction timed out';
          kill();
        },
        20 * 60 * 1000,
      );
      child.stdout.on('data', (data) => {
        result += data;
        if (result.length > 2 * 1024 * 1024) {
          failure = 'Worker output exceeded limit';
          kill();
        }
      });
      child.stderr.on('data', (data) => {
        failure = (failure + data).slice(-2000);
        const stage = /stage (\w+)/g;
        const stages = [...failure.matchAll(stage)];
        if (stages.length) job.phase = stages.at(-1)[1];
        const matches = [...failure.matchAll(/frames (\d+)\/(\d+)/g)];
        if (matches.length) {
          const last = matches.at(-1);
          job.percent = Math.floor((Number(last[1]) / Number(last[2])) * 100);
        }
      });
      child.on('error', (error) => {
        clearTimeout(timer);
        reject(error);
      });
      child.stdin.on('error', (error) => {
        failure = error.message;
      });
      child.on('close', (code) => {
        clearTimeout(timer);
        if (code !== 0) return reject(new Error(failure || 'Frame worker failed'));
        try {
          resolve(JSON.parse(result));
        } catch (error) {
          reject(error);
        }
      });
      child.stdin.end(
        JSON.stringify({
          source,
          output,
          assetId: job.assetId,
          identity: job.identity,
          times: job.times,
          range: job.range,
          cachedSourceHash: cached
            ? {sha256: cached.report.sourceSha256, fingerprint: cached.report.sourceFingerprint}
            : undefined,
          fullResolution: job.fullResolution,
          transcribe: job.transcribe === true,
          model: fileURLToPath(new URL('../models/whisper.cpp/ggml-small.en.bin', import.meta.url)),
        }),
      );
    });
  }
  async function tick() {
    if (running || busy()) return;
    const job = jobs.find((j) => j.status === 'queued');
    if (!job) return;
    running = true;
    let completed;
    try {
      const {file: source, asset} = await catalog.resolve(job.assetId);
      if (reviewIdentity(asset) !== job.identity) throw new Error('Source revision changed');
      const capacity = await statfs(directory);
      if (capacity.bavail * capacity.bsize < 11 * 1024 ** 3)
        throw new Error('Insufficient space for derived frames');
      job.status = 'running';
      job.phase = 'verifying';
      job.percent = 0;
      await save();
      const report = await worker(job, source, path.join(directory, job.id));
      const current = await catalog.resolve(job.assetId);
      if (reviewIdentity(current.asset) !== job.identity)
        throw new Error('Source changed during extraction');
      job.report = report;
      job.status = 'ready';
      job.phase = 'complete';
      job.percent = 100;
      job.completedAt = new Date().toISOString();
    } catch (error) {
      job.status = 'failed';
      job.phase = 'failed';
      job.error = error.message.slice(-1200);
    } finally {
      try {
        await save();
        if (job.status === 'ready') {
          completed = {
            jobId: job.id,
            completedAt: job.completedAt,
            transcriptReady:
              job.transcribe === true &&
              ['ready', 'no-audio'].includes(job.report?.transcript?.status),
          };
        }
      } catch (error) {
        console.error('Frame job save failed:', error.message);
      }
      running = false;
    }
    if (completed && onReady) {
      void Promise.resolve(completed)
        .then(onReady)
        .catch((error) => console.error('Frame completion observer failed:', error.message));
    }
    return completed;
  }
  async function add(input) {
    const allowed = [
      'assetId',
      'identity',
      'times',
      'fullResolution',
      'requestId',
      'transcribe',
      'range',
    ];
    if (Object.keys(input).some((k) => !allowed.includes(k)))
      throw new Error('Unsupported frame request field');
    if (
      !/^[a-f0-9]{32}$/.test(input.assetId) ||
      !/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/.test(input.requestId) ||
      !Array.isArray(input.times) ||
      input.times.length < 1 ||
      input.times.length > 48 ||
      input.times.some((t) => !Number.isFinite(t) || t < 0) ||
      typeof input.fullResolution !== 'boolean' ||
      (input.transcribe !== undefined && typeof input.transcribe !== 'boolean')
    )
      throw new Error('Choose a catalog asset, 1–48 timestamps, request ID and resolution');
    const normalizedTimes = [...new Set(input.times.map((t) => Math.round(t * 1000) / 1000))].sort(
      (a, b) => a - b,
    );
    const range = input.range;
    if (
      range !== undefined &&
      (!range ||
        Object.keys(range).some((key) => !['start', 'end'].includes(key)) ||
        !Number.isFinite(range.start) ||
        !Number.isFinite(range.end) ||
        range.start < 0 ||
        range.end <= range.start ||
        range.end - range.start > 1800 ||
        normalizedTimes.some((time) => time < range.start || time >= range.end))
    )
      throw new Error('Choose a valid range of at most 1800 seconds containing every sample');
    const {asset} = await catalog.resolve(input.assetId);
    if (reviewIdentity(asset) !== input.identity) throw new Error('Source revision changed');
    const existing = jobs.find((j) => j.id === input.requestId);
    if (existing) {
      if (
        JSON.stringify([
          existing.assetId,
          existing.identity,
          existing.times,
          existing.fullResolution,
          existing.transcribe,
          existing.range ?? null,
        ]) !==
        JSON.stringify([
          input.assetId,
          input.identity,
          normalizedTimes,
          input.fullResolution,
          input.transcribe === true,
          range ? {start: range.start, end: range.end} : null,
        ])
      )
        throw new Error('Request ID already used');
      return existing;
    }
    if (jobs.filter((j) => ['queued', 'running'].includes(j.status)).length >= 4)
      throw new Error('Frame queue full; retry after current work finishes');
    const job = {
      id: input.requestId,
      assetId: input.assetId,
      identity: input.identity,
      times: [...new Set(input.times.map((t) => Math.round(t * 1000) / 1000))].sort(
        (a, b) => a - b,
      ),
      fullResolution: input.fullResolution,
      transcribe: input.transcribe === true,
      ...(range ? {range: {start: range.start, end: range.end}} : {}),
      status: 'queued',
      phase: 'waiting',
      percent: 0,
      createdAt: new Date().toISOString(),
      error: null,
    };
    jobs.push(job);
    await save();
    void tick();
    return job;
  }
  const decorate = (job) => ({
    ...job,
    report: job.report
      ? {
          ...job.report,
          contactSheet: job.report.frames.length ? `/frames/${job.id}/contact.jpg` : null,
          frames: job.report.frames.map((frame) => ({
            ...frame,
            preview: `/frames/${job.id}/${frame.preview}`,
            still: frame.still ? `/frames/${job.id}/${frame.still}` : null,
          })),
        }
      : null,
  });
  async function artifact(id, name) {
    const job = jobs.find((j) => j.id === id && j.status === 'ready');
    if (!job) throw new Error('Frame job not ready');
    const {asset} = await catalog.resolve(job.assetId);
    if (reviewIdentity(asset) !== job.identity) throw new Error('Frame source is stale');
    const allowed = new Set([
      'contact.jpg',
      ...job.report.frames.flatMap((f) => [f.preview, f.still]).filter(Boolean),
    ]);
    if (!allowed.has(name)) throw new Error('Unknown frame artifact');
    const result = await realpath(path.join(directory, id, name));
    if (!result.startsWith((await realpath(directory)) + path.sep))
      throw new Error('Frame path escaped archive');
    return result;
  }
  async function acceptExternal(result, receipt) {
    const {asset} = await catalog.resolve(result.assetId);
    if (reviewIdentity(asset) !== result.identity)
      throw new Error('Transcript source revision changed');
    const prior = jobs.find((j) => j.id === result.jobId);
    if (prior) {
      if (prior.workerReceipt !== receipt) throw new Error('Transcript receipt conflict');
      await save();
      return;
    }
    jobs.push({
      id: result.jobId,
      assetId: result.assetId,
      identity: result.identity,
      times: [],
      fullResolution: false,
      transcribe: true,
      status: 'ready',
      phase: 'complete',
      percent: 100,
      createdAt: new Date().toISOString(),
      error: null,
      workerReceipt: receipt,
      report: {duration: result.durationSeconds, frames: [], transcript: result.payload},
    });
    await save();
  }
  return {
    acceptExternal,
    add: async (input) => decorate(await add(input)),
    tick,
    list: () => {
      const names = new Map(catalog.all().map((asset) => [asset.id, asset.name]));
      return jobs.map((job) => ({...decorate(job), assetName: names.get(job.assetId) ?? null}));
    },
    artifact,
  };
}
