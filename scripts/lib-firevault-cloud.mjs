import {contentRelease, peerReleaseStatus, requirePeerRelease} from './lib-firevault-release.mjs';
import {serviceOrigin} from './lib-firevault-deployment.mjs';
import {editMirror, mirrorHeld} from './lib-firevault-cloud-import.mjs';
import {sourceUrl} from './lib-firevault-provenance.mjs';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {Readable, Transform} from 'node:stream';
import {pipeline} from 'node:stream/promises';

export function normalizeCloudClip(clip) {
  if (!/^[a-f0-9-]{36}$/.test(clip.id ?? '') || typeof clip.name !== 'string') return null;
  const allowed = new Set([`/api/clips/${clip.id}/video`, `/api/clips/${clip.id}/original`]);
  const preview = allowed.has(clip.preview) ? clip.preview : null;
  const youtube = /^[A-Za-z0-9_-]{11}$/.test(clip.youtube?.id ?? '')
    ? {
        id: clip.youtube.id,
        url: `https://www.youtube.com/watch?v=${clip.youtube.id}`,
        channel: typeof clip.youtube.channel === 'string' ? clip.youtube.channel : 'YouTube',
        start: Number.isFinite(clip.youtube.start) ? clip.youtube.start : null,
        end: Number.isFinite(clip.youtube.end) ? clip.youtube.end : null,
        review: clip.youtube.review !== false,
      }
    : null;
  return {
    id: clip.id,
    name: clip.name,
    source: 'vm',
    sourceUrl: sourceUrl(
      clip.sourceUrl ??
        clip.youtube?.url ??
        clip.vod?.url ??
        (clip.kick?.channel ? `https://kick.com/${clip.kick.channel}` : null),
    ),
    location: youtube ? 'YouTube clips' : 'Stream VM',
    folder: youtube?.channel ?? clip.kick?.channel ?? 'Cloud clips',
    youtube,
    bytes: clip.size ?? 0,
    modified: Date.parse(clip.createdAt) || 0,
    status: clip.status,
    stage: clip.stage ?? clip.status,
    percent: Math.min(100, Math.max(0, Number(clip.percent) || 0)),
    preview,
    thumbnail: Boolean(clip.thumbnail),
    publishing: clip.publishing?.status ?? null,
    librarySource: clip.librarySource === true,
    publishedVerified: clip.publishing?.visibilityVerified === true,
    duration: Number.isFinite(clip.duration) ? clip.duration : null,
    mediaRemoved: Boolean(clip.mediaRemovedAt),
  };
}
function finishedEdit(row) {
  return (
    row?.status === 'completed' &&
    !row.librarySource &&
    !row.mediaRemoved &&
    row.preview === `/api/clips/${row.id}/video`
  );
}

function sameEdit(row, prior) {
  return (
    finishedEdit(row) &&
    row.sourceUrl === prior.sourceUrl &&
    row.editMirror &&
    row.editMirror.sha256 === prior.editMirror?.sha256
  );
}

export async function createCloudLibrary({
  origin,
  snapshot,
  fetcher = fetch,
  beforeTransfer = async () => {},
  importer,
  requireEditMirror = false,
}) {
  origin = serviceOrigin(origin, 'VM origin');
  let rows = [],
    pending = null;
  const transfers = new Map();
  const revisions = new Map();
  let youtubeCache = null,
    youtubeChecked = 0;
  async function youtubeStatus() {
    if (youtubeCache && Date.now() - youtubeChecked < 15000) return youtubeCache;
    const response = await fetcher(origin + '/api/youtube-source', {
      signal: AbortSignal.timeout(15000),
      redirect: 'error',
    });
    if (!response.ok)
      throw new Error(`YouTube source status unavailable (HTTP ${response.status}).`);
    const data = await response.json();
    if (!data.ok || !data.settings || !Array.isArray(data.videos))
      throw new Error('Invalid YouTube source status.');
    youtubeCache = {
      ok: true,
      settings: {
        enabled: data.settings.enabled === true,
        title: data.settings.title,
        url: data.settings.url,
        review: data.settings.review !== false,
        message: data.settings.message,
      },
      sessionConfigured: data.sessionConfigured === true,
      videos: data.videos.map((video) => ({
        id: video.id,
        title: video.title,
        status: video.status,
        message: video.message,
        clips: video.clips ?? [],
        through: video.through ?? null,
        duration: video.duration,
      })),
    };
    youtubeChecked = Date.now();
    return youtubeCache;
  }
  const status = {origin, phase: 'loading', count: 0, updatedAt: null, error: null};
  async function startYouTube() {
    youtubeChecked = 0;
    const current = await youtubeStatus();
    if (!current.sessionConfigured)
      throw new Error('Connect YouTube downloads on the VM first. No jobs were started.');
    const channel = new URL(current.settings.url);
    if (
      channel.protocol !== 'https:' ||
      channel.hostname !== 'www.youtube.com' ||
      !/^\/(?:@[A-Za-z0-9_.-]+|channel\/UC[A-Za-z0-9_-]+)$/.test(channel.pathname)
    )
      throw new Error('Save the intended YouTube channel in source setup first.');
    async function send(route, method, body) {
      const response = await fetcher(origin + route, {
        method,
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify(body),
        signal: AbortSignal.timeout(20000),
        redirect: 'error',
      });
      const data = await response.json();
      if (!response.ok || !data.ok) throw new Error(data.error || 'YouTube source update failed.');
    }
    await send('/api/youtube-source', 'PUT', {url: channel.href, enabled: true, review: true});
    for (const video of current.videos.filter((item) => item.status === 'needs-signin')) {
      if (!/^[A-Za-z0-9_-]{11}$/.test(video.id)) throw new Error('Invalid saved YouTube video ID.');
      await send(`/api/youtube-source/${video.id}/retry`, 'POST', {});
    }
    youtubeChecked = 0;
    return youtubeStatus();
  }
  if (snapshot)
    try {
      const saved = JSON.parse(await readFile(snapshot, 'utf8'));
      rows = saved.items;
      status.count = rows.length;
      status.updatedAt = saved.updatedAt;
      status.phase = 'cached';
    } catch (error) {
      if (error.code !== 'ENOENT') status.error = 'Cloud cache unavailable.';
    }
  async function update() {
    try {
      const response = await fetcher(origin + '/api/clips', {
        signal: AbortSignal.timeout(20000),
        redirect: 'error',
      });
      if (!response.ok) throw new Error(`VM returned HTTP ${response.status}.`);
      const data = await response.json();
      if (!data.ok || !Array.isArray(data.clips))
        throw new Error('VM library response was invalid.');
      status.release = peerReleaseStatus(data.integration?.release);
      rows = data.clips
        .map((clip) => {
          const row = normalizeCloudClip(clip);
          if (requireEditMirror && finishedEdit(row)) row.editMirror = editMirror(clip.editMirror);
          return row;
        })
        .filter(Boolean);
      status.count = rows.length;
      status.updatedAt = new Date().toISOString();
      status.phase = 'ready';
      status.error = null;
      if (snapshot) {
        await writeFile(
          snapshot + '.tmp',
          JSON.stringify({items: rows, updatedAt: status.updatedAt}),
        );
        await rename(snapshot + '.tmp', snapshot);
      }
    } catch (error) {
      status.phase = 'offline';
      status.error =
        error.name === 'TimeoutError'
          ? 'VM refresh timed out; showing cached clips.'
          : error.message;
    }
    if (!requireEditMirror) return;
    // Only the latest compatible catalog can support a ready readback.
    // Duplicate IDs are ambiguous even when one row looks usable.
    revisions.clear();
    if (status.phase === 'ready' && status.release?.compatible) {
      for (const row of rows) revisions.set(row.id, revisions.has(row.id) ? null : row);
    }
    for (const [id, transfer] of transfers) {
      if (transfer.status === 'copying' || !transfer.editMirror) continue;
      if (!sameEdit(revisions.get(id), transfer)) transfers.delete(id);
    }
  }
  function refresh() {
    if (!pending)
      pending = update().finally(() => {
        pending = null;
      });
    return pending;
  }
  function all(query = '') {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return rows.filter((row) =>
      words.every((word) => (row.name + ' ' + row.folder).toLowerCase().includes(word)),
    );
  }
  async function stream(req, res, id, kind) {
    const row = rows.find((item) => item.id === id);
    if (!row) throw new Error('VM clip not found.');
    const route = kind === 'thumbnail' ? `/api/clips/${id}/thumbnail` : row.preview;
    if (!route) throw new Error('VM clip is still processing or its media is no longer available.');
    const abort = new AbortController();
    const timer = setTimeout(() => abort.abort(), 30000);
    res.on('close', () => abort.abort());
    try {
      const response = await fetcher(origin + route, {
        method: req.method,
        headers: req.headers.range ? {Range: req.headers.range} : {},
        signal: abort.signal,
        redirect: 'error',
      });
      clearTimeout(timer);
      if (![200, 206, 416].includes(response.status))
        throw new Error(`VM media unavailable (HTTP ${response.status}).`);
      const headers = {};
      for (const name of ['content-type', 'content-length', 'content-range', 'accept-ranges'])
        if (response.headers.has(name)) headers[name] = response.headers.get(name);
      headers['Cache-Control'] =
        kind === 'thumbnail' ? 'private, max-age=3600' : 'private, max-age=0';
      if (
        kind === 'video' &&
        new URL(req.url, 'http://localhost').searchParams.get('download') === '1'
      )
        headers['Content-Disposition'] = `attachment; filename="firevault-${id}.mp4"`;
      res.writeHead(response.status, headers);
      if (req.method === 'HEAD' || !response.body) {
        res.end();
        return;
      }
      await pipeline(Readable.fromWeb(response.body), res);
    } finally {
      clearTimeout(timer);
    }
  }
  async function importVideo(id, uploads, candidate) {
    await refresh();
    if (status.phase !== 'ready') throw new Error('Fresh VM release identity is required.');
    requirePeerRelease(status.release?.observed);
    const row = rows.find((item) => item.id === id);
    if (!row?.preview) throw new Error('This VM clip has no available video.');
    const bound = requireEditMirror && (candidate !== undefined || row.preview.endsWith('/video'));
    const confirm = async () => {
      await refresh();
      if (!sameEdit(revisions.get(id), row)) throw mirrorHeld();
    };
    if (bound) {
      if (!importer || !sameEdit(revisions.get(id), candidate ?? row)) throw mirrorHeld();
    } else if (transfers.get(id)?.status === 'ready') return transfers.get(id).asset;
    if (!importer) await beforeTransfer();
    if ([...transfers.values()].some((item) => item.status === 'copying'))
      throw new Error('A VM clip is already being copied. Wait for it to finish.');
    const transfer = {id, status: 'copying', percent: 0, error: null};
    if (bound) Object.assign(transfer, {editMirror: row.editMirror, sourceUrl: row.sourceUrl});
    transfers.set(id, transfer);
    const abort = new AbortController();
    const timer = setTimeout(() => abort.abort(), 15 * 60 * 1000);
    let input;
    try {
      if (importer) {
        const result = await importer(
          row,
          uploads,
          (percent) => {
            transfer.percent = percent;
          },
          confirm,
        );
        if (bound) {
          if (
            !result?.asset ||
            result.verifiedSha256 !== row.editMirror.sha256 ||
            !sameEdit(revisions.get(id), row)
          )
            throw mirrorHeld();
          transfer.verifiedAt = new Date().toISOString();
        }
        transfer.status = 'ready';
        transfer.asset = bound ? result.asset : result;
        return transfer.asset;
      }
      const response = await fetcher(origin + row.preview, {
        headers: {'X-Content-Release': JSON.stringify(contentRelease)},
        signal: abort.signal,
        redirect: 'error',
      });
      if (!response.ok || !response.body)
        throw new Error(`VM download unavailable (HTTP ${response.status}).`);
      const source = Readable.fromWeb(response.body);
      input = new Transform({
        transform(chunk, _encoding, done) {
          beforeTransfer().then(() => done(null, chunk), done);
        },
      });
      source.on('error', (error) => input.destroy(error));
      input.on('close', () => source.destroy());
      source.pipe(input);
      input.headers = {'content-length': response.headers.get('content-length')};
      const name = row.name.replace(/\.[^.]+$/, '') + '.mp4';
      const result = await uploads.receive(input, name, (percent) => {
        transfer.percent = percent;
      });
      await uploads.recordSource?.(result, row.sourceUrl);
      transfer.status = 'ready';
      transfer.asset = result.asset;
      return result.asset;
    } catch (error) {
      transfer.status = error.code === 'edit-mirror-held' ? 'held' : 'failed';
      transfer.error = error.message;
      throw error;
    } finally {
      input?.destroy();
      abort.abort();
      clearTimeout(timer);
    }
  }
  async function archiveReady(uploads) {
    if ([...transfers.values()].some((item) => item.status === 'copying')) return;
    try {
      await beforeTransfer();
      if (requireEditMirror) {
        if (pending) await pending;
        if (status.phase !== 'ready') throw new Error('Fresh VM release identity is required.');
        requirePeerRelease(status.release?.observed);
      }
      const row = rows.find(
        (item) =>
          finishedEdit(item) &&
          (!requireEditMirror || revisions.get(item.id)?.editMirror) &&
          !['ready', 'held'].includes(transfers.get(item.id)?.status),
      );
      if (row) await importVideo(row.id, uploads, row);
      const held =
        requireEditMirror &&
        rows.some(
          (item) =>
            finishedEdit(item) &&
            (!revisions.get(item.id)?.editMirror || transfers.get(item.id)?.status === 'held'),
        );
      status.transferHold = held ? mirrorHeld().message : null;
    } catch (error) {
      status.transferHold = error.message;
    }
  }
  return {
    archiveReady,
    status,
    refresh,
    all,
    stream,
    importVideo,
    youtubeStatus,
    startYouTube,
    transfers: () => [...transfers.values()],
  };
}
