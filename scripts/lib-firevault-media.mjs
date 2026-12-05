import {execFile, spawn} from 'node:child_process';
import {promisify} from 'node:util';
import {stat, statfs, readFile, writeFile, rename, mkdir} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import path from 'node:path';
import {createReadStream} from 'node:fs';

const exec = promisify(execFile);
export function renderWithProgress(command, args, options) {
  return new Promise((resolve, reject) => {
    const child = spawn(command, ['-progress', 'pipe:1', '-nostats', ...args], {
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let buffer = '',
      errors = '';
    const timer = setTimeout(() => child.kill('SIGTERM'), options.timeout);
    child.stdout.on('data', (chunk) => {
      buffer += chunk.toString();
      const lines = buffer.split('\n');
      buffer = lines.pop();
      for (const line of lines) {
        const match = /^out_time_us=(\d+)$/.exec(line);
        if (match) options.onProgress?.(Number(match[1]) / 1000000);
      }
    });
    child.stderr.on('data', (chunk) => {
      errors = (errors + chunk.toString()).slice(-2000);
    });
    child.on('error', (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.on('close', (code) => {
      clearTimeout(timer);
      if (code === 0) resolve();
      else reject(new Error(errors || 'Video render stopped.'));
    });
  });
}
export async function probe(file) {
  const {stdout} = await exec(
    'ffprobe',
    ['-v', 'error', '-show_entries', 'format=duration:stream=codec_type', '-of', 'json', file],
    {timeout: 30000, maxBuffer: 65536},
  );
  const data = JSON.parse(stdout);
  const duration = Number(data.format?.duration);
  if (
    !Number.isFinite(duration) ||
    duration <= 0 ||
    !data.streams.some((s) => s.codec_type === 'video')
  )
    throw new Error('Cannot read video duration.');
  return duration;
}
export function validatePlan(plan, duration) {
  const {start, end, mute} = plan;
  if (
    !Number.isFinite(start) ||
    !Number.isFinite(end) ||
    start < 0 ||
    end <= start ||
    end > duration ||
    end - start > 120 ||
    typeof mute !== 'boolean'
  ) {
    throw new Error('Choose a valid range of at most 120 seconds within the video.');
  }
  return {start, end, mute};
}
export function simplePlan(prompt, duration) {
  const text = prompt.toLowerCase().trim().replace(/[.!]$/, '');
  const match = text.match(
    /^(?:trim|clip|cut)(?: from)? (\d+(?:\.\d+)?)\s*(?:s|seconds)?\s*(?:to|-)\s*(\d+(?:\.\d+)?)\s*(?:s|seconds)?(?:[, ]+(mute|muted|no audio))?$/,
  );
  if (match)
    return validatePlan(
      {start: Number(match[1]), end: Number(match[2]), mute: Boolean(match[3])},
      duration,
    );
  const first = text.match(
    /^(?:make |clip |keep )?(?:the )?first (\d+(?:\.\d+)?)\s*(?:s|seconds)(?:[, ]+(mute|muted|no audio))?$/,
  );
  if (first)
    return validatePlan({start: 0, end: Number(first[1]), mute: Boolean(first[2])}, duration);
  throw new Error(
    'Try “clip 10 to 30 seconds” or “first 20 seconds, mute”. This version supports trim and mute, not visual scene understanding.',
  );
}
export function renderArguments(input, output, plan, normalization = null) {
  return [
    '-nostdin',
    '-hide_banner',
    '-loglevel',
    'error',
    '-n',
    '-threads',
    '1',
    '-filter_threads',
    '1',
    '-ss',
    String(plan.start),
    '-i',
    input,
    '-t',
    String(plan.end - plan.start),
    '-map',
    '0:v:0',
    ...(!plan.mute ? ['-map', '0:a:0?'] : []),
    '-vf',
    (normalization ? normalization.filter + ',' : '') +
      "scale=w='min(1920,iw)':h='min(1920,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2",
    '-c:v',
    'libx264',
    '-threads',
    '1',
    '-preset',
    'veryfast',
    '-crf',
    '20',
    '-pix_fmt',
    'yuv420p',
    ...(plan.mute ? ['-an'] : ['-c:a', 'aac', '-b:a', '128k']),
    ...(normalization?.outputArgs ?? []),
    '-movflags',
    '+faststart',
    output,
  ];
}
async function fileHash(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}
export async function createGenerations({
  directory,
  catalog,
  render = renderWithProgress,
  blocked = () => false,
  finishing = null,
}) {
  await catalog.online();
  await mkdir(directory).catch((error) => {
    if (error.code !== 'EEXIST') throw error;
  });
  const segmentDirectory = path.join(directory, '.story-segments');
  await mkdir(segmentDirectory, {recursive: true});
  const outputPath = (row) =>
    path.join(row.internal ? segmentDirectory : directory, row.id + '.mp4');
  const index = path.join(directory, 'generations.json');
  let rows = [];
  try {
    rows = JSON.parse(await readFile(index, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  for (const row of rows)
    if (['queued', 'rendering'].includes(row.status)) {
      row.status = 'failed';
      row.error = 'Server restarted during this edit. Submit a new generation to retry.';
    }
  let busy = false;
  let retryTimer;
  let saving = Promise.resolve();
  const save = () => {
    const content = JSON.stringify(rows);
    const task = saving
      .catch(() => {})
      .then(async () => {
        await catalog.online();
        await writeFile(index + '.tmp', content);
        await rename(index + '.tmp', index);
      });
    saving = task;
    return task;
  };
  await save();
  async function processNext() {
    if (busy) return;
    const row = rows.find((item) => item.status === 'queued');
    if (!row) return;
    if (blocked()) {
      retryTimer ??= setTimeout(() => {
        retryTimer = null;
        void processNext();
      }, 5000).unref();
      return;
    }
    busy = true;
    try {
      row.status = 'rendering';
      row.percent = 0;
      await save();
      const {file, asset} = await catalog.resolve(row.sourceId);
      if (asset.bytes !== row.sourceBytes || asset.modified !== row.sourceModified)
        throw new Error('Source changed; create a new plan.');
      const capacity = await statfs(directory);
      if (capacity.bavail * capacity.bsize < 10 * 1024 ** 3)
        throw new Error('Less than 10 GiB free on the output drive.');
      const output = outputPath(row);
      row.stage = 'checking-source-profile';
      const normalization = await finishing?.preflight({file, asset});
      row.normalization = normalization ?? null;
      row.stage = 'rendering-review-edit';
      await render(
        normalization?.command ?? 'ffmpeg',
        renderArguments(file, output, row.plan, normalization),
        {
          timeout: 15 * 60 * 1000,
          maxBuffer: 1024 * 1024,
          onProgress: (seconds) => {
            row.percent = Math.min(
              99,
              Math.floor((seconds / (row.plan.end - row.plan.start)) * 100),
            );
          },
        },
      );
      if (finishing)
        row.finishing = await finishing.finish({
          file: output,
          normalization,
          asset,
          render,
          onStage: (stage) => {
            row.stage = stage;
            row.percent = null;
          },
          onProgress: (percent) => {
            row.percent = percent;
          },
        });
      await catalog.online();
      const after = await catalog.resolve(row.sourceId);
      if (after.asset.bytes !== row.sourceBytes || after.asset.modified !== row.sourceModified)
        throw new Error('Source changed during rendering; finished output cannot be accepted.');
      const duration = await probe(output);
      if (Math.abs(duration - (row.plan.end - row.plan.start)) > 1)
        throw new Error('Rendered duration failed validation.');
      row.sha256 = await fileHash(output);
      row.status = 'ready';
      row.stage = 'ready-for-human-review';
      row.percent = 100;
      row.completedAt = new Date().toISOString();
    } catch (error) {
      row.status = 'failed';
      row.error = error.message.slice(0, 300);
    } finally {
      try {
        await save();
      } catch (error) {
        console.error('FireVault state persistence failed:', error.code ?? 'drive unavailable');
      }
      busy = false;
      void processNext();
    }
  }
  async function add(sourceId, prompt, plan, requestId, {storyId = null} = {}) {
    if (!/^[a-f0-9-]{36}$/.test(requestId ?? '')) throw new Error('Invalid edit request identity.');
    const existing = rows.find((row) => row.id === requestId);
    if (existing) {
      if (existing.sourceId !== sourceId || existing.prompt !== prompt)
        throw new Error('Request identity already used.');
      return existing;
    }
    const {asset} = await catalog.resolve(sourceId);
    const repeated = rows.find((row) => row.id === requestId);
    if (repeated) return repeated;
    if (rows.filter((row) => ['queued', 'rendering'].includes(row.status)).length >= 4)
      throw new Error('Four edits are already waiting. Try again after one finishes.');
    const row = {
      id: requestId,
      sourceId,
      ...(storyId ? {storyId, internal: true} : {}),
      sourceName: asset.name,
      sourceBytes: asset.bytes,
      sourceModified: asset.modified,
      prompt,
      plan,
      status: 'queued',
      createdAt: new Date().toISOString(),
    };
    rows.push(row);
    await save();
    void processNext();
    return row;
  }
  async function resolve(id) {
    await catalog.online();
    const row = rows.find((item) => item.id === id && item.status === 'ready');
    if (!row) throw new Error('Generation is not ready.');
    const file = outputPath(row);
    return {file, info: await stat(file)};
  }
  async function registerStory(story) {
    if (rows.some((row) => row.id === story.id)) throw new Error('Story output already registered');
    const output = path.join(directory, story.id + '.mp4');
    const duration = await probe(output);
    if (Math.abs(duration - story.duration) > 1) throw new Error('Story output duration mismatch');
    rows.push({
      id: story.id,
      sourceId: story.shots[0].assetId,
      sourceName: story.prompt.replace(/[\r\n]/g, ' ').slice(0, 80) + '.mp4',
      prompt: story.prompt,
      status: 'ready',
      stage: 'ready-for-human-review',
      percent: 100,
      createdAt: story.createdAt,
      completedAt: new Date().toISOString(),
      sha256: await fileHash(output),
      story: {
        shots: story.shots,
        gaps: story.gaps,
        segmentIds: story.segmentIds,
        finishingEvidence: story.finishingEvidence,
      },
      plan: {start: 0, end: duration, mute: false},
    });
    await save();
  }
  return {add, resolve, registerStory, list: () => [...rows].reverse()};
}
