import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {readFile, rename, rm, mkdtemp} from 'node:fs/promises';
import path from 'node:path';
import {readSourceEvidence} from './lib-firevault-source-profile.mjs';
import {sourceTransform} from './lib-firevault-transforms.mjs';
import {normalizationPlan} from './lib-firevault-normalization.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {
  colorPlan,
  motionEvidence,
  stabilizationPlan,
  candidateImproves,
} from './lib-firevault-finishing-plan.mjs';

const exec = promisify(execFile);
const base = ['-nostdin', '-hide_banner', '-v', 'error', '-threads', '1', '-filter_threads', '1'];
async function metadata(file) {
  const {stdout} = await exec(
    'ffprobe',
    [
      '-v',
      'error',
      '-select_streams',
      'v:0',
      '-show_entries',
      'stream=width,height,color_transfer,color_primaries,color_space,color_range:stream_side_data:format=duration',
      '-of',
      'json',
      file,
    ],
    {timeout: 30000, maxBuffer: 65536},
  );
  const p = JSON.parse(stdout),
    v = p.streams?.[0],
    duration = Number(p.format?.duration);
  if (
    !v ||
    !Number.isFinite(duration) ||
    duration <= 0 ||
    !Number.isInteger(v.width) ||
    !Number.isInteger(v.height)
  )
    throw new Error('Finishing could not verify the video stream');
  return {...v, duration};
}
export async function sampleFinishingFrames(file, duration) {
  const {stdout} = await exec(
    'ffmpeg',
    [
      ...base,
      '-i',
      file,
      '-an',
      '-vf',
      `fps=${7 / duration}:start_time=0,scale=160:90`,
      '-frames:v',
      '7',
      '-pix_fmt',
      'rgb24',
      '-f',
      'rawvideo',
      'pipe:1',
    ],
    {encoding: 'buffer', timeout: 120000, maxBuffer: 1024 * 1024},
  );
  const size = 160 * 90 * 3;
  if (!stdout.length || stdout.length % size) throw new Error('Incomplete finishing color samples');
  const samples = [];
  for (let offset = 0; offset < stdout.length; offset += size) {
    let total = 0,
      dark = 0,
      bright = 0,
      borderDark = 0,
      borders = 0;
    for (let i = 0; i < size; i += 3) {
      const luma =
        0.2126 * stdout[offset + i] +
        0.7152 * stdout[offset + i + 1] +
        0.0722 * stdout[offset + i + 2];
      total += luma;
      dark += Number(luma < 8);
      bright += Number(luma > 247);
      const pixel = i / 3,
        x = pixel % 160,
        y = Math.floor(pixel / 160);
      if (x < 8 || x >= 152 || y < 5 || y >= 85) {
        borders++;
        borderDark += Number(luma < 8);
      }
    }
    samples.push({
      mean: total / 14400,
      dark: dark / 14400,
      bright: bright / 14400,
      borderDark: borderDark / borders,
    });
  }
  return samples;
}
async function measureMotion(file, directory, name, meta) {
  const log = path.join(directory, name + '.csv');
  await exec(
    'ffmpeg',
    [
      ...base,
      '-i',
      file,
      '-an',
      '-vf',
      `fps=15,scale=640:640:force_original_aspect_ratio=decrease:force_divisible_by=2,deshake=rx=16:ry=16:edge=blank:filename=${name}.csv`,
      '-f',
      'null',
      '-',
    ],
    {cwd: directory, timeout: 180000, maxBuffer: 65536},
  );
  const csv = await readFile(log, 'utf8');
  if (csv.length > 512 * 1024) throw new Error('Motion measurements exceed the bounded clip limit');
  const factor = Math.min(640 / meta.width, 640 / meta.height);
  return {
    ...motionEvidence(csv),
    width: Math.floor((meta.width * factor) / 2) * 2,
    height: Math.floor((meta.height * factor) / 2) * 2,
  };
}
async function encode(input, output, filters, render, duration, onProgress) {
  await render(
    'ffmpeg',
    [
      ...base,
      '-n',
      '-i',
      input,
      '-map',
      '0:v:0',
      '-map',
      '0:a?',
      '-vf',
      filters.join(','),
      '-c:v',
      'libx264',
      '-threads',
      '1',
      '-preset',
      'veryfast',
      '-crf',
      '18',
      '-pix_fmt',
      'yuv420p',
      '-c:a',
      'copy',
      '-movflags',
      '+faststart',
      output,
    ],
    {
      timeout: 15 * 60 * 1000,
      onProgress: (seconds) => onProgress?.(Math.min(99, Math.floor((seconds / duration) * 100))),
    },
  );
}
async function readReviews(directory) {
  try {
    return JSON.parse(await readFile(path.join(directory, 'quality.json'), 'utf8')).reviews ?? {};
  } catch (error) {
    if (error.code === 'ENOENT') return {};
    throw error;
  }
}
export function createFinishing({stateDirectory}) {
  async function preflight({file, asset}) {
    const meta = await metadata(file),
      evidence = (await readSourceEvidence(stateDirectory))[asset.id];
    const normalization = normalizationPlan(meta, evidence, reviewIdentity(asset));
    if (!normalization)
      return sourceTransform(stateDirectory, asset.id, reviewIdentity(asset), evidence);
    const command =
      process.env.FIREVAULT_COLOR_FFMPEG || '/opt/homebrew/opt/ffmpeg-full/bin/ffmpeg';
    const {stdout} = await exec(command, ['-hide_banner', '-filters'], {
      timeout: 30000,
      maxBuffer: 1024 * 1024,
    });
    if (!/\bzscale\b/.test(stdout))
      throw new Error('Color-managed FFmpeg with zscale is required for HDR normalization.');
    return {...normalization, command};
  }
  async function finish({file, asset, render, onStage, onProgress, normalization = null}) {
    const directory = await mkdtemp(path.join(path.dirname(file), '.finishing-'));
    try {
      const meta = await metadata(file);
      if (meta.duration > 121)
        throw new Error('Automatic finishing is limited to selected clips of 120 seconds');
      onStage?.('checking-color');
      const [allEvidence, reviews, before] = await Promise.all([
        readSourceEvidence(stateDirectory),
        readReviews(stateDirectory),
        sampleFinishingFrames(file, meta.duration),
      ]);
      const evidence = normalization
        ? {
            identity: reviewIdentity(asset),
            profile: 'rec709',
            status: 'embedded-evidence',
            sourceHint: allEvidence[asset.id]?.sourceHint,
          }
        : allEvidence[asset.id];
      let color = colorPlan({
        evidence,
        review: normalization ? null : reviews[asset.id],
        identity: reviewIdentity(asset),
        samples: before,
      });
      let stabilization = {status: 'not-measured', apply: false};
      let motion;
      const streamOverlay = /stream|tiktok|twitch|kick/i.test(
        `${evidence?.sourceHint ?? ''} ${asset.folder ?? ''} ${asset.name ?? ''}`,
      );
      if (streamOverlay) stabilization = {status: 'preserved-stream-overlay', apply: false};
      else {
        onStage?.('measuring-camera-motion');
        motion = await measureMotion(file, directory, 'before', meta);
        stabilization = stabilizationPlan(motion, motion);
      }
      let result = file;
      if (stabilization.apply) {
        onStage?.('stabilizing');
        const radius = Math.min(
          64,
          Math.max(16, Math.ceil((16 * meta.width) / motion.width / 16) * 16),
        );
        const candidate = path.join(directory, 'stabilized.mp4');
        const cropWidth = Math.floor((meta.width * 0.92) / 2) * 2,
          cropHeight = Math.floor((meta.height * 0.92) / 2) * 2;
        const filters = [
          `deshake=rx=${radius}:ry=${radius}:edge=blank`,
          `crop=${cropWidth}:${cropHeight},scale=${meta.width}:${meta.height}`,
        ];
        await encode(file, candidate, filters, render, meta.duration, onProgress);
        onStage?.('checking-stabilization');
        const afterMotion = await measureMotion(candidate, directory, 'after', meta);
        const afterColor = await sampleFinishingFrames(candidate, meta.duration);
        if (candidateImproves(motion, afterMotion, before, afterColor)) {
          result = candidate;
          stabilization = {
            ...stabilization,
            status: 'applied',
            beforeJitter: motion.jitter,
            afterJitter: afterMotion.jitter,
          };
        } else
          stabilization = {
            status: 'needs-motion-review',
            apply: false,
            reason: 'Candidate did not improve measured jitter without edge/highlight regressions',
          };
      }
      if (color.filter) {
        onStage?.('balancing-color');
        const candidate = path.join(directory, 'balanced.mp4');
        const comparison = await sampleFinishingFrames(result, meta.duration);
        await encode(result, candidate, [color.filter], render, meta.duration, onProgress);
        const after = await sampleFinishingFrames(candidate, meta.duration);
        if (
          after.length === comparison.length &&
          after.every(
            (s, i) =>
              s.bright <= comparison[i].bright + 0.01 && s.dark <= comparison[i].dark + 0.02,
          )
        )
          result = candidate;
        else
          color = {
            status: 'needs-lighting-review',
            reason: 'Color candidate increased clipped highlights or crushed shadows',
            filter: null,
          };
      }
      onStage?.('verifying-finished-video');
      const final = await metadata(result);
      if (normalization && (final.color_transfer !== 'bt709' || final.color_primaries !== 'bt709'))
        throw new Error('Normalized output lost its verified Rec.709 tags');
      if (
        Math.abs(final.duration - meta.duration) > 0.15 ||
        final.width !== meta.width ||
        final.height !== meta.height
      )
        throw new Error('Finishing changed clip geometry or duration unexpectedly');
      await exec(
        'ffmpeg',
        [...base, '-xerror', '-i', result, '-map', '0:v:0', '-map', '0:a?', '-f', 'null', '-'],
        {timeout: 180000, maxBuffer: 65536},
      );
      if (result !== file) await rename(result, file);
      return {
        version: 1,
        normalization,
        color,
        stabilization,
        reviewRequired: true,
        publicationAuthorized: false,
        sourceIdentity: reviewIdentity(asset),
        coverage:
          'Motion checked across the selected clip; color/edge checks use seven samples, not full visual approval',
      };
    } finally {
      await rm(directory, {recursive: true, force: true});
    }
  }
  return {preflight, finish};
}
