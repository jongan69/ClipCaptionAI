import {createHash, randomUUID} from 'node:crypto';
import {createReadStream} from 'node:fs';
import {stat} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
const exec = promisify(execFile);
import {reviewIdentity} from './lib-firevault-review.mjs';
import {canonicalQualityVersion} from './lib-firevault-worker-contracts.mjs';
import {workerError} from './lib-firevault-worker-pilot.mjs';
export function createWorkerSources({
  catalog,
  store,
  workerId,
  busy = () => false,
  inspect = () => null,
  transcriptVersion = null,
  transcribed = () => false,
}) {
  const cache = new Map();
  let running = false;
  const deferred = new Map();
  const missing = (a) => {
    const identity = reviewIdentity(a);
    if (
      inspect(a)?.status !== 'ready' &&
      !store.has(a.id, identity, 'quality', canonicalQualityVersion)
    )
      return ['quality', canonicalQualityVersion];
    if (
      transcriptVersion &&
      !transcribed(a) &&
      !store.has(a.id, identity, 'transcribe', transcriptVersion)
    )
      return ['transcribe', transcriptVersion];
    return null;
  };
  const signature = (s) => JSON.stringify([s.dev, s.ino, s.size, s.mtimeMs, s.ctimeMs]);
  async function fingerprint(asset) {
    const source = await catalog.resolve(asset.id);
    if (reviewIdentity(source.asset) !== reviewIdentity(asset))
      throw workerError(409, 'Catalog revision changed');
    const before = await stat(source.file),
      key = signature(before);
    const old = cache.get(asset.id) || store.fingerprint(asset.id);
    if (old?.key === key) return {file: source.file, digest: old.digest};
    const hash = createHash('sha256');
    for await (const bytes of createReadStream(source.file)) hash.update(bytes);
    const after = await stat(source.file);
    if (signature(after) !== key) throw workerError(409, 'Source changed while hashing');
    const digest = hash.digest('hex');
    cache.set(asset.id, {key, digest});
    store.remember(asset.id, key, digest);
    return {file: source.file, digest};
  }
  async function resolve(spec) {
    const asset = catalog.all().find((a) => a.id === spec.assetId);
    if (!asset || reviewIdentity(asset) !== spec.identity || asset.bytes !== spec.mediaBytes)
      throw workerError(409, 'Source revision changed');
    const source = await fingerprint(asset);
    if (source.digest !== spec.sourceSha256 || spec.mediaSha256 !== spec.sourceSha256)
      throw workerError(409, 'Source checksum changed');
    return source.file;
  }
  async function tick() {
    if (running || busy()) return;
    running = true;
    let asset;
    try {
      const queued = store
        .summary()
        .counts.filter((r) => ['queued', 'leased'].includes(r.state))
        .reduce((sum, r) => sum + r.count, 0);
      if (queued >= 20) return;
      await catalog.online();
      asset = catalog
        .all()
        .filter((a) => !a.offline)
        .sort((a, b) => b.modified - a.modified)
        .find((a) => (deferred.get(a.id) || 0) < Date.now() && missing(a));
      if (!asset) return;
      if (asset.bytes > 20 * 1024 ** 3)
        throw new Error('Source exceeds worker cache admission; needs ranged preprocessing');
      const local = await catalog.resolve(asset.id);
      const probe = await exec(
        'ffprobe',
        [
          '-v',
          'error',
          '-show_entries',
          'format=duration:stream=codec_type,width,height',
          '-of',
          'json',
          local.file,
        ],
        {timeout: 15000, maxBuffer: 65536},
      );
      const metadata = JSON.parse(probe.stdout);
      const duration = Number(metadata.format?.duration);
      const videos = metadata.streams?.filter((s) => s.codec_type === 'video') || [];
      if (videos.length !== 1 || videos[0].width * videos[0].height > 35389440)
        throw new Error('Video stream layout outside qualified worker coverage');
      if (!Number.isFinite(duration) || duration <= 0 || duration > 7200)
        throw new Error('Duration outside qualified worker coverage');
      const pending = missing(asset);
      if (!pending) return;
      const [task, processingVersion] = pending;
      if (
        task === 'transcribe' &&
        metadata.streams.filter((s) => s.codec_type === 'audio').length !== 1
      )
        throw new Error('Audio stream selection requires qualification');
      const source = await fingerprint(asset);
      store.enqueue(
        {
          version: 1,
          jobId: randomUUID(),
          task,
          assetId: asset.id,
          identity: reviewIdentity(asset),
          sourceSha256: source.digest,
          mediaSha256: source.digest,
          mediaBytes: asset.bytes,
          processingVersion,
          limits: {
            maxProcessingSeconds: task === 'quality' ? 600 : 7200,
            maxDurationSeconds: 7200,
            maxPixels: 35389440,
            maxThreads: 2,
          },
        },
        workerId,
      );
      store.clearHold(asset.id);
    } catch (error) {
      if (asset) {
        store.hold(asset.id, error.message);
        deferred.set(asset.id, Date.now() + 3600000);
      } else throw error;
    } finally {
      running = false;
    }
  }
  return {tick, resolve, busy: () => running};
}
