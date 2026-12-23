#!/usr/bin/env bun
import fs from 'node:fs';
import path from 'node:path';
import {loadEnv, outputsRoot, parseArgs} from './lib.mjs';
import {timestampSlug} from './clipkit-lib.mjs';

const args = parseArgs(process.argv.slice(2));
const usage = `
Usage:
  bun run fal:image-edit -- --image approved-source.jpg --prompt "Replace only the background with a studio sweep" --approved-for-generated-marketing

Options:
  --image FILE_OR_HTTPS_URL  Source image. Repeat the flag for multiple references.
  --prompt TEXT              Required edit instruction.
  --mask FILE_OR_HTTPS_URL   Optional black/white mask; white pixels may change.
  --quality LEVEL            low, medium, or high. Default: medium.
  --output FILE              Default: outputs/fal/image-edit-<timestamp>/edited.png.
  --approved-for-generated-marketing
                              Required acknowledgement: output is for reviewed marketing/B-roll,
                              not an eBay source-of-truth or main listing image.
  --dry-run                  Validate local inputs and print the provider request without calling fal.

Requires FAL_KEY in .env or the environment. This local CLI only runs in Bun;
the key is not sent to Electron's renderer or saved in its generation manifest.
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
if (!images.length) throw new Error(`Provide at least one --image.\n${usage}`);
if (args['approved-for-generated-marketing'] !== true) {
  throw new Error(
    'Refusing to run without --approved-for-generated-marketing. Generated assets must not be used as source-of-truth or eBay main listing images.',
  );
}
loadEnv();
if (!process.env.FAL_KEY && args['dry-run'] !== true)
  throw new Error('FAL_KEY is required in .env or the environment.');

const quality = String(args.quality ?? 'medium');
if (!['low', 'medium', 'high'].includes(quality))
  throw new Error('--quality must be low, medium, or high.');
const outDir = path.resolve(
  args.output
    ? path.dirname(String(args.output))
    : path.join(outputsRoot, 'fal', `image-edit-${timestampSlug()}`),
);
const output = path.resolve(args.output ?? path.join(outDir, 'edited.png'));

if (args['dry-run'] === true) {
  const sources = images.map((source) => {
    if (/^https:\/\//i.test(source)) return {source, remote: true};
    const resolved = path.resolve(source);
    return {source: resolved, remote: false, exists: fs.existsSync(resolved)};
  });
  console.log(
    JSON.stringify(
      {
        provider: 'fal',
        model: 'openai/gpt-image-2/edit',
        prompt,
        quality,
        sources,
        output,
        dry_run: true,
      },
      null,
      2,
    ),
  );
  process.exit(0);
}
