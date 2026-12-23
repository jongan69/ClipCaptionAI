#!/usr/bin/env bun
import path from 'node:path';
import {loadEnv, outputsRoot, parseArgs} from './lib.mjs';
import {timestampSlug} from './clipkit-lib.mjs';

const args = parseArgs(process.argv.slice(2));
const usage = `
Usage:
  bun run fal:reference-video -- --image approved-product.jpg --prompt "Slow orbit around the exact supplied item; preserve labels, finish, and included accessories" --approved-for-generated-marketing

Options:
  --image FILE_OR_HTTPS_URL  One to three approved reference images. Repeat for each image.
  --prompt TEXT              Required animation instruction.
  --duration SECONDS         Default: 5. Must be 1-8.
  --resolution RESOLUTION    Default: 1080p. Allowed: 720p, 1080p.
  --output FILE              Default: outputs/fal/reference-video-<timestamp>/proof.mp4.
  --approved-for-generated-marketing
                              Required acknowledgement: output is a reviewed marketing/B-roll proof,
                              not evidence of actual product condition or included accessories.
  --dry-run                  Validate inputs and print the planned muted proof job without calling fal.

Requires FAL_KEY in .env or the environment. The request always disables native
audio and writes a manifest with source hashes, request ID, output hash, and QA status.
`;

if (args.help || args.h) {
  console.log(usage);
  process.exit(0);
}
if(args['dry-run']!==true)throw new Error('Remote AI media generation is disabled. Use a locally installed model or existing assets.');


const valuesFor = (key) =>
  process.argv
    .slice(2)
    .flatMap((value, index, all) =>
      value === `--${key}` && all[index + 1] && !all[index + 1].startsWith('--')
        ? [all[index + 1]]
        : [],
    );
const prompt = String(args.prompt ?? '').trim();
const images = valuesFor('image');
if (!prompt) throw new Error(`Missing --prompt.\n${usage}`);
if (images.length < 1 || images.length > 3) throw new Error('Provide one to three --image values.');
if (args['approved-for-generated-marketing'] !== true) {
  throw new Error(
    'Refusing to run without --approved-for-generated-marketing. Generated video cannot be product-condition evidence.',
  );
}
const duration = Number(args.duration ?? 5);
if (!Number.isInteger(duration) || duration < 1 || duration > 8)
  throw new Error('--duration must be an integer from 1 to 8.');
const resolution = String(args.resolution ?? '1080p');
if (!['720p', '1080p'].includes(resolution)) throw new Error('--resolution must be 720p or 1080p.');
loadEnv();
if (!process.env.FAL_KEY && args['dry-run'] !== true)
  throw new Error('FAL_KEY is required in .env or the environment.');

const outDir = path.resolve(
  args.output
    ? path.dirname(String(args.output))
    : path.join(outputsRoot, 'fal', `reference-video-${timestampSlug()}`),
);
const output = path.resolve(args.output ?? path.join(outDir, 'proof.mp4'));
if (args['dry-run'] === true) {
  console.log(
    JSON.stringify(
      {
        provider: 'fal',
        model: 'fal-ai/veo3.1/reference-to-video',
        prompt,
        duration,
        resolution,
        generate_audio: false,
        images,
        output,
        dry_run: true,
      },
      null,
      2,
    ),
  );
  process.exit(0);
}
