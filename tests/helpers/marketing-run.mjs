import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {fixture, root, run} from './marketing-fixture.mjs';
import {generationKey} from '../../scripts/marketing/generation.mjs';
export const execute = (fx, action, args = []) =>
  run(process.execPath, [path.join(root, 'scripts/marketing.mjs'), action, ...args], fx.env);
export const success = (result) => {
  assert.equal(result.status, 0, result.stderr);
  return JSON.parse(result.stdout.trim());
};
export const setup = (t, {paid = false, output = false, slides = false} = {}) => {
  const fx = fixture(t);
  const generated = path.join(fx.directory, 'generated.mp4');
  const campaign = path.join(fx.directory, 'campaign.json');
  fs.writeFileSync(
    campaign,
    JSON.stringify({
      id: 'safety',
      product: {id: 'demo', name: 'Demo'},
      objective: 'Verify safe execution.',
      variants: [
        {
          id: 'vertical',
          durationSeconds: 5,
          ...(slides
            ? {format: 'carousel', slides: [{src: generated, headline: 'Demo', durationSeconds: 5}]}
            : {}),
          cta: 'Go',
          intents: paid
            ? [
                {
                  type: 'generation',
                  provider: 'higgsfield',
                  estimateArgv: ['generate', 'cost', 'fake'],
                  argv: ['generate', 'create', ...(output ? ['--output', generated] : [])],
                  output: generated,
                },
              ]
            : [],
          timeline: slides
            ? []
            : [
                ...(paid
                  ? [{type: 'video', src: generated, startSeconds: 0, durationSeconds: 4}]
                  : []),
                {type: 'end-card', startSeconds: 4, durationSeconds: 1, text: 'Go'},
              ],
        },
      ],
    }),
  );
  success(execute(fx, 'plan', ['--campaign', campaign, '--run-id', 'safety']));
  success(execute(fx, 'estimate', ['--run', 'safety']));
  success(execute(fx, 'approve', ['--run', 'safety', '--budget-credits', paid ? '3' : '0']));
  return {...fx, directoryRun: path.join(fx.campaigns, 'safety'), generated};
};

// Recreate a saved provider receipt from the pre-local-only record contract.
// No provider command is invoked and fixtures never use customer media.
export const seedHistoricalGeneration = (directoryRun, outputs = {}) => {
  const plan = JSON.parse(fs.readFileSync(path.join(directoryRun, 'plan.json'), 'utf8'));
  const runFile = path.join(directoryRun, 'run.json');
  const record = JSON.parse(fs.readFileSync(runFile, 'utf8'));
  for (const variant of plan.variants) {
    for (const intent of variant.intents.filter((item) => item.type === 'generation')) {
      const key = generationKey(intent, plan.capabilityFingerprint);
      if (Object.hasOwn(record.providerJobs, key)) continue;
      if (!Object.hasOwn(outputs, intent.output)) continue;
      const content = outputs[intent.output];
      const status = content === null ? 'pending' : 'complete';
      if (content !== null) fs.writeFileSync(intent.output, content);
      record.providerJobs[key] = {id: 'historical-' + key.slice(0, 12), status};
    }
  }
  fs.writeFileSync(runFile, JSON.stringify(record));
  return record.providerJobs;
};
