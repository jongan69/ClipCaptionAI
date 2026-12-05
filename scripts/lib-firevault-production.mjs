import {contentRelease, peerReleaseStatus, requirePeerRelease} from './lib-firevault-release.mjs';
import {serviceOrigin} from './lib-firevault-deployment.mjs';
import {readSource} from './lib-firevault-provenance.mjs';
import {createReadStream} from 'node:fs';
import {readFile, writeFile, rename, stat, realpath} from 'node:fs/promises';
import {createHash, randomUUID} from 'node:crypto';
import path from 'node:path';
import {setTimeout as pace} from 'node:timers/promises';

export function supportsSourceAttribution(integration, clips) {
  if (integration === undefined) return clips.some((clip) => Object.hasOwn(clip, 'sourceUrl'));
  return (
    integration?.contract === 'clipcaptionai.content-system' &&
    integration.version === 1 &&
    integration.sourceLibrary === 1 &&
    integration.sourceAttribution === true &&
    integration.rawSourcePublishing === false
  );
}

// Compatibility adapter to the VM authority. The persisted digest is the job key;
// restart or a lost HTTP response must never allocate a second upload ID.
export async function createProductionBridge({
  catalog,
  root,
  stateFile,
  origin,
  expectedPostAccount,
  selectedAssetIds = [],
  fetcher = fetch,
  beforeTransfer = async () => {},
}) {
  origin = serviceOrigin(origin, 'VM origin');
  if (
    !Array.isArray(selectedAssetIds) ||
    selectedAssetIds.some((id) => typeof id !== 'string' || !id)
  )
    throw new Error('VM source selection must be an array of asset IDs.');
  const selected = new Set(selectedAssetIds);
  let jobs = {};
  try {
    jobs = JSON.parse(await readFile(stateFile, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  const status = {
    phase: 'waiting',
    pending: 0,
    selectionMode: 'explicit-assets-only',
    selected: selected.size,
    verified: 0,
    held: 0,
    file: null,
    percent: null,
    error: null,
  };
  let active = false;
  const save = async () => {
    await writeFile(stateFile + '.tmp', JSON.stringify(jobs), {mode: 0o600});
    await rename(stateFile + '.tmp', stateFile);
  };
  async function request(route, method = 'GET', body) {
    const response = await fetcher(origin + route, {
      method,
      redirect: 'error',
      signal: AbortSignal.timeout(60000),
      headers:
        body instanceof Buffer
          ? {
              'Content-Type': 'application/octet-stream',
              'X-Content-Release': JSON.stringify(contentRelease),
            }
          : {
              'Content-Type': 'application/json',
              'X-Content-Release': JSON.stringify(contentRelease),
            },
      body: body === undefined ? undefined : body instanceof Buffer ? body : JSON.stringify(body),
    });
    if (!response.ok)
      throw new Error(`VM ${route.split('?')[0]} failed (HTTP ${response.status}).`);
    const data = await response.json();
    if (data.ok !== true) throw new Error('VM did not acknowledge the request.');
    return data;
  }
  async function identify(asset) {
    const resolved = await catalog.resolve(asset.id);
    const canonical = await realpath(resolved.file);
    const archive = await realpath(root);
    if (!canonical.startsWith(archive + path.sep))
      throw new Error('Production input must be an archived copy.');
    const before = await stat(canonical);
    const hash = createHash('sha256');
    for await (const chunk of createReadStream(canonical)) hash.update(chunk);
    const after = await stat(canonical);
    if (before.size !== after.size || before.mtimeMs !== after.mtimeMs)
      throw new Error('Footage changed during hashing.');
    const sha256 = hash.digest('hex');
    const sourceUrl = await readSource(path.dirname(canonical), asset.id, sha256);
    return {
      sourceUrl,
      file: canonical,
      bytes: before.size,
      modified: before.mtimeMs,
      sha256,
    };
  }
  async function transfer(job) {
    await beforeTransfer();
    const info = await stat(job.file);
    if (info.size !== job.bytes || info.mtimeMs !== job.modified)
      throw new Error('Queued original changed; transfer paused.');
    const result = await request('/api/clips', 'POST', {
      uploadId: job.id,
      fingerprint: job.sha256,
      name: job.name,
      size: job.bytes,
      librarySource: true,
      ...(job.sourceUrl ? {sourceUrl: job.sourceUrl} : {}),
    });
    let received = result.received ?? 0;
    const chunkBytes = result.chunkBytes;
    if (
      !Number.isSafeInteger(received) ||
      received < 0 ||
      received > job.bytes ||
      !Number.isSafeInteger(chunkBytes) ||
      chunkBytes < 1 ||
      chunkBytes > 16 * 1024 ** 2
    )
      throw new Error('VM returned invalid transfer limits.');
    status.phase = 'uploading';
    status.file = job.name;
    if (received < job.bytes)
      for await (const chunk of createReadStream(job.file, {
        start: received,
        highWaterMark: Math.min(chunkBytes, 64 * 1024),
      })) {
        await beforeTransfer();
        const next = await request(`/api/clips/${job.id}/chunk?offset=${received}`, 'PUT', chunk);
        if (next.received !== received + chunk.length)
          throw new Error('VM upload offset disagrees; reconcile on next attempt.');
        received = next.received;
        status.percent = Math.floor((received / job.bytes) * 100);
        await pace(Math.ceil((chunk.length * 1000) / (32 * 1024)));
      }
    await request(`/api/clips/${job.id}/complete`, 'POST', {});
    job.phase = 'verifying';
    await save();
    status.phase = 'verifying';
  }
  async function reconcile(clips) {
    for (const job of Object.values(jobs)) {
      const clip = clips.find((row) => row.id === job.id);
      if (clip?.sourceVerification) {
        if (
          clip.sourceVerification.sha256 !== job.sha256 ||
          clip.sourceVerification.bytes !== job.bytes
        )
          throw new Error('VM source verification does not match the archived original.');
        job.phase = 'verified';
      } else if (clip?.status === 'failed') {
        job.phase = 'held';
        job.error = clip.error ?? 'VM verification failed.';
      }
    }
    await save();
    status.verified = Object.values(jobs).filter((job) => job.phase === 'verified').length;
    status.held = Object.values(jobs).filter((job) => job.phase === 'held').length;
  }
  async function admit(runtime, clips, pending) {
    const candidates = catalog
      .all()
      .filter(
        (asset) =>
          selected.has(asset.id) &&
          /^FireVault\/(Imports|Uploads)\//.test(asset.relative ?? '') &&
          !/^[a-f0-9-]{36}-vm-[a-f0-9-]{36}\.mp4$/.test(asset.name) &&
          !Object.values(jobs).some(
            (job) => job.assetId === asset.id || job.aliases?.includes(asset.id),
          ),
      );
    status.pending = candidates.length + (pending ? 1 : 0);
    const asset = candidates
      .sort((a, b) => a.modified - b.modified)
      .find((candidate) => runtime.freeBytes >= 16 * 1024 ** 3 + 2 * candidate.bytes);
    const size = pending?.bytes ?? asset?.bytes;
    if (!size) {
      status.phase = candidates.length ? 'paused' : 'waiting';
      status.error = candidates.length
        ? 'Waiting for VM storage capacity; archived originals are retained.'
        : null;
      return null;
    }
    if (
      runtime.storagePaused ||
      runtime.backlogPaused ||
      runtime.stats?.processing > 0 ||
      runtime.freeBytes < 16 * 1024 ** 3 + 2 * size
    ) {
      status.phase = 'paused';
      status.error = 'Waiting for VM capacity; archived originals are retained.';
      return null;
    }
    let job = pending;
    if (!job) {
      status.phase = 'hashing';
      status.file = asset.name;
      const input = await identify(asset);
      if (jobs[input.sha256]) {
        jobs[input.sha256].aliases ??= [];
        jobs[input.sha256].aliases.push(asset.id);
        await save();
        status.phase = 'waiting';
        return null;
      }
      const existing = clips.find(
        (clip) =>
          clip.librarySource === true &&
          !clip.mediaRemovedAt &&
          clip.sourceVerification?.sha256 === input.sha256 &&
          clip.sourceVerification.bytes === input.bytes,
      );
      job = {
        ...input,
        assetId: asset.id,
        name:
          path.basename(input.file, path.extname(input.file)).slice(0, 180) +
          path.extname(input.file),
        id: existing?.id ?? randomUUID(),
        phase: existing ? 'verified' : 'uploading',
      };
      jobs[input.sha256] = job;
      await save();
      if (existing) {
        status.phase = 'waiting';
        return null;
      }
    }
    return job;
  }
  async function tick() {
    if (active) return;
    active = true;
    try {
      await catalog.online();
      const {clips, autoPostAccount, integration} = await request('/api/clips');
      if (
        !expectedPostAccount ||
        autoPostAccount?.replace(/^@/, '') !== expectedPostAccount.replace(/^@/, '')
      )
        throw new Error('VM account changed; automatic intake paused.');
      if (!Array.isArray(clips)) throw new Error('VM inventory unavailable.');
      await reconcile(clips);
      const pending = Object.values(jobs).find((job) =>
        ['uploading', 'verifying'].includes(job.phase),
      );
      if (pending?.phase === 'verifying') {
        status.phase = 'verifying';
        status.file = pending.name;
        status.percent = 100;
        status.error = null;
        return;
      }
      if (pending && !selected.has(pending.assetId)) {
        status.phase = 'paused';
        status.error =
          'This source is no longer selected for VM transfer; its partial copy is retained.';
        return;
      }
      status.release = peerReleaseStatus(integration?.release);
      requirePeerRelease(integration?.release);
      await beforeTransfer();
      const autopilot = await request('/api/autopilot');
      if (autopilot.settings?.enabled !== true) {
        status.phase = 'paused';
        status.error = 'VM automation is disabled; automatic intake is paused.';
        return;
      }
      const runtime = autopilot.runtime;
      if (
        !runtime ||
        !Number.isFinite(Date.parse(runtime.at)) ||
        Date.now() - Date.parse(runtime.at) > 120000 ||
        !Number.isFinite(runtime.freeBytes)
      )
        throw new Error('Fresh VM storage measurements are required.');
      const job = await admit(runtime, clips, pending);
      if (!job) return;
      if (job.sourceUrl && !supportsSourceAttribution(integration, clips)) {
        status.phase = 'paused';
        status.error =
          'Waiting for the VM source-attribution update before transferring this footage.';
        return;
      }
      status.error = null;
      await transfer(job);
    } catch (error) {
      status.phase = ['network-held', 'release-mismatch'].includes(error.code) ? 'paused' : 'error';
      status.error = error.message;
    } finally {
      active = false;
    }
  }
  return {status, tick};
}
