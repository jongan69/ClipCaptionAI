import {canonicalQuality} from './lib-firevault-worker-contracts.mjs';
import {prunePreviewCache} from './lib-firevault-cache.mjs';
import {readSourceEvidence, assertSourceColorCorrection} from './lib-firevault-source-profile.mjs';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {mkdir, readFile, writeFile, rename, stat, statfs} from 'node:fs/promises';
import {spawn, execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {createHash, randomUUID} from 'node:crypto';
import {reviewIdentity} from './lib-firevault-review.mjs';
const exec = promisify(execFile);
const binary = fileURLToPath(
  new URL('../rust/firevault/target/release/firevault-quality', import.meta.url),
);
function worker(input) {
  return new Promise((resolve, reject) => {
    const child = spawn(binary, [], {detached: true, stdio: ['pipe', 'pipe', 'pipe']});
    let output = '',
      failure = '';
    const kill = () => {
      try {
        process.kill(-child.pid, 'SIGTERM');
      } catch (error) {
        if (error.code !== 'ESRCH') failure = error.message;
      }
    };
    const timer = setTimeout(() => {
      failure = 'Quality processing timed out';
      kill();
    }, 90000);
    child.stdout.on('data', (chunk) => {
      output += chunk;
      if (output.length > 1024 * 1024) kill();
    });
    child.stderr.on('data', (chunk) => {
      failure = (failure + chunk).slice(-1500);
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
      if (code !== 0) return reject(new Error(failure || 'Quality worker failed'));
      try {
        resolve(JSON.parse(output));
      } catch (error) {
        reject(error);
      }
    });
    child.stdin.end(JSON.stringify(input));
  });
}
export async function createQuality({
  stateDirectory,
  directory,
  catalog,
  busy = () => false,
  delegated = () => false,
  load = () => os.loadavg()[0],
}) {
  await catalog.online();
  await mkdir(directory, {recursive: true});
  const file = path.join(stateDirectory, 'quality.json'),
    policyFile = path.join(stateDirectory, 'quality-policy.json');
  let state = {version: 1, assets: {}, reviews: {}, history: []};
  try {
    state = JSON.parse(await readFile(file, 'utf8'));
    if (state.version !== 1 || !state.assets || !state.reviews || !Array.isArray(state.history))
      throw new Error('Unsupported quality state');
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  let interactiveUntil = 0;
  let running = false,
    status = {phase: 'waiting', message: 'Checking quality policy'},
    tail = Promise.resolve();
  function save() {
    const task = tail.then(async () => {
      const temp = file + '.' + randomUUID() + '.tmp';
      await writeFile(temp, JSON.stringify(state), {mode: 0o600, flag: 'wx'});
      await rename(temp, file);
    });
    tail = task.catch(() => {});
    return task;
  }
  const current = (asset) =>
    state.assets[asset.id]?.identity === reviewIdentity(asset) ? state.assets[asset.id] : null;
  async function read(query = '', offset = 0) {
    const terms = query.toLowerCase().split(/\s+/).filter(Boolean),
      all = catalog.all();
    const rows = all.map((asset) => ({
      id: asset.id,
      name: asset.name,
      folder: asset.folder,
      modified: asset.modified,
      offline: Boolean(asset.offline),
      identity: reviewIdentity(asset),
      analysis: current(asset),
      review: state.reviews[asset.id] ?? null,
    }));
    const matches = rows
      .filter((row) =>
        terms.every((term) =>
          `${row.name} ${row.folder} ${row.analysis?.report?.flags.join(' ') || ''}`
            .toLowerCase()
            .includes(term),
        ),
      )
      .sort((a, b) => b.modified - a.modified);
    return {
      status,
      counts: {
        total: rows.length,
        analyzed: rows.filter((r) => r.analysis?.status === 'ready').length,
        failed: rows.filter((r) => r.analysis?.status === 'failed').length,
        offline: rows.filter((r) => r.offline).length,
        reviewed: rows.filter(
          (r) => r.review?.identity === r.identity && r.review.correction.decision === 'accepted',
        ).length,
      },
      items: matches.slice(offset, offset + 24),
      total: matches.length,
      offset,
      warning:
        'Three-frame screening only. Dark/bright flags may be intentional lighting. Accepted current recipes apply to new local review edits; existing exports stay unchanged. This is not model training.',
    };
  }
  async function tick() {
    if (running) return;
    running = true;
    try {
      const policy = JSON.parse(
        await readFile(policyFile, 'utf8').catch((error) => {
          if (error.code === 'ENOENT') return '{"enabled":false}';
          throw error;
        }),
      );
      if (!policy.enabled) {
        status = {phase: 'paused', message: 'Quality screening is disabled'};
        return;
      }
      if (Date.now() < interactiveUntil || busy() || load() > 8) {
        status = {phase: 'waiting', message: 'Waiting for CPU/media capacity'};
        return;
      }
      const {stdout} = await exec('/usr/sbin/sysctl', ['vm.swapusage']);
      const swap = /used = ([\d.]+)M/.exec(stdout);
      if (!swap || Number(swap[1]) > 5120) {
        status = {phase: 'waiting', message: 'Waiting for memory capacity'};
        return;
      }
      await catalog.online();
      const candidates = catalog
        .all()
        .filter((a) => !a.offline)
        .sort((a, b) => b.modified - a.modified);
      const asset = candidates.find((a) => {
        if (delegated(a)) return false;
        const old = current(a);
        return (
          !old ||
          (old.status === 'failed' &&
            old.attempts < 3 &&
            Date.now() - Date.parse(old.at) > 86400000)
        );
      });
      if (!asset) {
        status = {
          phase: 'caught-up',
          message:
            'Available footage screened or deferred after failures; visual review still required',
        };
        return;
      }
      const identity = reviewIdentity(asset),
        attempts = (current(asset)?.attempts ?? 0) + 1;
      status = {phase: 'analyzing', assetId: asset.id, message: asset.name};
      try {
        const source = await catalog.resolve(asset.id),
          report = await worker({action: 'analyze', source: source.file});
        const after = await catalog.resolve(asset.id);
        if (reviewIdentity(after.asset) !== identity)
          throw new Error('Source changed during analysis');
        state.assets[asset.id] = {
          identity,
          status: 'ready',
          report,
          attempts,
          at: new Date().toISOString(),
        };
      } catch (error) {
        state.assets[asset.id] = {
          identity,
          status: 'failed',
          error: error.message,
          attempts,
          at: new Date().toISOString(),
        };
      }
      await save();
      status = {phase: 'waiting', message: 'Next source will run when capacity is available'};
    } catch (error) {
      status = {phase: 'error', message: error.message};
    } finally {
      running = false;
    }
  }
  async function sourceFor(input) {
    const source = await catalog.resolve(input.assetId);
    if (reviewIdentity(source.asset) !== input.identity) throw new Error('Source changed; reload');
    return source;
  }
  async function validateCorrection(input) {
    const evidence = await readSourceEvidence(stateDirectory);
    assertSourceColorCorrection(evidence[input.assetId], input.identity);
    const analysis = state.assets[input.assetId];
    if (analysis?.identity !== input.identity || analysis.status !== 'ready')
      throw new Error('Wait for source quality screening first');
    if (analysis.report.flags.includes('hdr-transform-required'))
      throw new Error('HDR needs a verified normalization transform before SDR balancing');
    return worker({action: 'validate', correction: input.correction});
  }
  async function review(input) {
    await sourceFor(input);
    const correction = await validateCorrection(input);
    // Recheck revision after asynchronous validation so simultaneous submissions cannot overwrite.
    const old = state.reviews[input.assetId];
    if (!Number.isSafeInteger(input.revision) || input.revision !== (old?.revision ?? 0))
      throw new Error('Review changed; reload');
    const record = {
      assetId: input.assetId,
      identity: input.identity,
      revision: input.revision + 1,
      correction,
      updatedAt: new Date().toISOString(),
    };
    if (old) state.history.push(old);
    state.reviews[input.assetId] = record;
    await save();
    return {review: record};
  }
  async function preview(input) {
    interactiveUntil = Date.now() + 120000;
    if (running || busy()) throw new Error('Media worker busy; retry shortly');
    running = true;
    try {
      const source = await sourceFor(input),
        analysis = current(source.asset);
      if (
        !Number.isFinite(input.seconds) ||
        input.seconds < 0 ||
        !analysis?.report ||
        input.seconds >= analysis.report.duration
      )
        throw new Error('Choose a time within a screened source');
      const correction = input.correction ? await validateCorrection(input) : null;
      const key = createHash('sha256')
        .update(JSON.stringify([input.identity, input.seconds, correction]))
        .digest('hex');
      const output = path.join(directory, key + '.jpg');
      if (
        !(await stat(output).catch((error) => {
          if (error.code === 'ENOENT') return null;
          throw error;
        }))
      ) {
        const disk = await statfs(directory);
        if (disk.bavail * disk.bsize < 10 * 1024 ** 3)
          throw new Error('Preview paused: preserve 10 GiB free');
        await prunePreviewCache(directory, {maxBytes: 512 * 1024 ** 2});
        const temporary = path.join(directory, key + '.' + randomUUID() + '.jpg');
        await worker({
          action: 'preview',
          source: source.file,
          seconds: input.seconds,
          output: temporary,
          correction,
        });
        await sourceFor(input);
        await rename(temporary, output);
      }
      return {url: `/quality-preview/${key}.jpg`};
    } finally {
      running = false;
    }
  }
  function image(name) {
    if (!/^[a-f0-9]{64}\.jpg$/.test(name)) throw new Error('Invalid preview');
    return path.join(directory, name);
  }
  async function acceptExternal(result, receipt) {
    if (running) throw new Error('Local quality worker busy; projection will retry');
    const source = await catalog.resolve(result.assetId);
    if (reviewIdentity(source.asset) !== result.identity)
      throw new Error('Projection source revision changed');
    canonicalQuality(result.payload);
    const prior = current(source.asset);
    if (prior?.workerReceipt === receipt) {
      await save();
      return;
    }
    state.assets[result.assetId] = {
      identity: result.identity,
      status: 'ready',
      report: result.payload,
      attempts: result.attempt,
      at: new Date().toISOString(),
      workerReceipt: receipt,
    };
    await save();
  }
  return {
    read,
    tick,
    review,
    preview,
    image,
    inspect: current,
    acceptExternal,
    busy: () => running,
  };
}
