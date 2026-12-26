import {createImagesRoute} from './lib-firevault-images-http.mjs';
import {contentRelease} from './lib-firevault-release.mjs';
import {workerNetworkRoute} from './lib-firevault-worker-stream-policy.mjs';
import {gradeIntakeRoute} from './lib-firevault-grade-intake.mjs';
import {gradingRoute} from './lib-firevault-grading-http.mjs';
import {pages} from './lib-firevault-pages.mjs';
import {soundRoute} from './lib-firevault-sound-http.mjs';
import {contextRoute} from './lib-firevault-context-http.mjs';
import {purposeRoute} from './lib-firevault-purpose-http.mjs';
import {storyRoute} from './lib-firevault-story-http.mjs';
import {qualityRoute} from './lib-firevault-quality-http.mjs';
import {curateLibrary} from './lib-firevault-policy.mjs';
import {discoveryOptions, discoverFootage} from './lib-firevault-discovery.mjs';
import {organizeReview} from './lib-firevault-organize.mjs';
import http from 'node:http';
import {createReadStream} from 'node:fs';
import {readFile} from 'node:fs/promises';
import path from 'node:path';
import {pipeline} from 'node:stream/promises';
import {randomBytes, randomUUID} from 'node:crypto';
export function byteRange(value, size) {
  if (!value) return null;
  const match = /^bytes=(\d*)-(\d*)$/.exec(value);
  if (!match || (!match[1] && !match[2])) throw new Error('Invalid byte range.');
  const start = match[1] ? Number(match[1]) : Math.max(0, size - Number(match[2]));
  const end = match[1] && match[2] ? Math.min(size - 1, Number(match[2])) : size - 1;
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start > end || start >= size)
    throw new Error('Invalid byte range.');
  return {start, end};
}
function json(res, status, value) {
  res.writeHead(status, {'Content-Type': 'application/json', 'Cache-Control': 'no-store'});
  res.end(JSON.stringify(value));
}
async function body(req) {
  if (!req.headers['content-type']?.startsWith('application/json')) throw new Error('Send JSON.');
  const chunks = [];
  let size = 0;
  for await (const chunk of req) {
    size += chunk.length;
    if (size > 8192) throw new Error('Request too large.');
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString());
}
async function stream(req, res, item) {
  let range;
  try {
    range = byteRange(req.headers.range, item.info.size);
  } catch {
    res.writeHead(416, {'Content-Range': `bytes */${item.info.size}`});
    res.end();
    return;
  }
  const types = {
    '.mp4': 'video/mp4',
    '.mov': 'video/quicktime',
    '.m4v': 'video/mp4',
    '.webm': 'video/webm',
    '.mkv': 'video/x-matroska',
  };
  const headers = {
    'Content-Type': types[path.extname(item.file).toLowerCase()] ?? 'application/octet-stream',
    'Accept-Ranges': 'bytes',
    'Content-Length': range ? range.end - range.start + 1 : item.info.size,
    'Cache-Control': 'private, max-age=0',
  };
  if (new URL(req.url, 'http://localhost').searchParams.get('download') === '1')
    headers['Content-Disposition'] =
      `attachment; filename="video${path.extname(item.file).replace(/[^.a-z0-9]/gi, '')}"; filename*=UTF-8''${encodeURIComponent(path.basename(item.file)).replace(/'/g, '%27')}`;
  if (range) headers['Content-Range'] = `bytes ${range.start}-${range.end}/${item.info.size}`;
  res.writeHead(range ? 206 : 200, headers);
  if (req.method === 'HEAD') {
    res.end();
    return;
  }
  try {
    await pipeline(createReadStream(item.file, range ?? {}), res);
  } catch (error) {
    if (error.code !== 'ERR_STREAM_PREMATURE_CLOSE') res.destroy();
  }
}
export function createFireVaultServer({
  catalog,
  generations,
  plan,
  probe,
  uiRoot,
  hosts,
  cloud = null,
  previews = null,
  uploads = null,
  camera = null,
  production = null,
  reviews = null,
  destinations = null,
  resumable = null,
  learning = null,
  libraryPolicy = null,
  filesLibrary = null,
  frameJobs = null,
  moments = null,
  indexer = null,
  ingestion = null,
  quality = null,
  workerHost = null,
  stories = null,
  purposes = null,
  sourceContext = null,
  gradingDirectory = null,
  gradeIntakeDirectory = null,
  imagesRoot = null,
  imagesPassword = null,
}) {
  const imageRoute = createImagesRoute({root: imagesRoot, password: imagesPassword, uiRoot});
  const token = randomBytes(24).toString('hex');
  let planning = false;
  function authorize(req) {
    if (req.headers['x-firevault-token'] !== token)
      throw new Error('Reload FireVault before submitting.');
    const origin = req.headers.origin;
    if (origin && origin !== `http://${req.headers.host}`)
      throw new Error('Cross-origin request rejected.');
  }
  async function mutate(req, res, url) {
    authorize(req);
    const input = await body(req);
    if (
      typeof input.sourceId !== 'string' ||
      typeof input.prompt !== 'string' ||
      input.prompt.trim().length < 3 ||
      input.prompt.length > 1500
    )
      throw new Error('Choose a source and enter a prompt of 3–1500 characters.');
    if (planning) throw new Error('Another edit is being planned. Try again shortly.');
    planning = true;
    try {
      const source = await catalog.resolve(input.sourceId);
      const duration = await probe(source.file);
      const edit = await plan(input.prompt, duration);
      if (url.pathname === '/api/plan') {
        json(res, 200, {ok: true, plan: edit, duration, requestId: randomUUID()});
        return;
      }
      // The client must explicitly confirm the same bounded plan before rendering.
      if (JSON.stringify(input.plan) !== JSON.stringify(edit))
        throw new Error('Plan changed. Preview the plan again before creating an edit.');
      json(res, 201, {
        ok: true,
        generation: await generations.add(input.sourceId, input.prompt, edit, input.requestId),
      });
    } finally {
      planning = false;
    }
  }
  function library(url) {
    const options = discoveryOptions(url.searchParams);
    const offset = Number(url.searchParams.get('offset') ?? 0);
    if (!Number.isSafeInteger(offset) || offset < 0) throw new Error('Invalid page.');
    const query = (url.searchParams.get('q') ?? '').slice(0, 200),
      scope = url.searchParams.get('scope') ?? 'all';
    let items = [];
    if (['all', 'local'].includes(scope)) items.push(...catalog.all(query));
    if (['all', 'vm', 'youtube'].includes(scope) && cloud)
      items.push(...cloud.all(query).filter((item) => scope !== 'youtube' || item.youtube));
    if (['all', 'edits'].includes(scope))
      items.push(
        ...generations
          .list()
          .filter((row) => !row.storyId)
          .filter((row) =>
            (row.sourceName + ' ' + row.prompt).toLowerCase().includes(query.toLowerCase()),
          )
          .map((row) => ({
            ...row,
            name: row.sourceName,
            source: 'edit',
            location: 'Mac edits',
            folder: row.prompt,
            modified: Date.parse(row.createdAt),
            preview: row.status === 'ready' ? `/generated/${row.id}` : null,
          })),
      );
    if (reviews) items = items.map(reviews.decorate);
    if (url.searchParams.get('view') === 'shortlist')
      items = items.filter((item) => item.review?.decision === 'shortlisted' && !item.review.stale);
    if (url.searchParams.get('available') === 'true')
      items = items.filter(
        (item) => !item.offline && (item.source === 'local' || Boolean(item.preview)),
      );
    const curation = curateLibrary(
      items,
      libraryPolicy,
      url.searchParams.get('includeArchive') === 'true',
    );
    const discovery = discoverFootage(curation.items, options);
    items = discovery.items;
    const archiveTotal = items.length;
    const review = url.searchParams.get('view') === 'review' ? organizeReview(items) : null;
    if (review)
      items = url.searchParams.has('sort')
        ? discoverFootage(review.items, options).items
        : review.items;
    return {
      ok: true,
      archiveTotal,
      curation: {
        excluded: curation.excluded,
        after: curation.after,
        includeArchive: curation.includeArchive,
      },
      discovery: {
        storageLocations: discovery.storageLocations,
        missingImportDates: discovery.missingImportDates,
      },
      candidateCount: review?.candidateCount ?? null,
      items: items.slice(offset, offset + 24),
      total: items.length,
      offset,
      status: catalog.status,
      cloud: cloud?.status ?? null,
      token,
    };
  }
  async function findAsset(id) {
    const local = catalog.all().find((item) => item.id === id);
    if (local) {
      await catalog.resolve(id);
      return local;
    }
    const remote = cloud?.all().find((item) => item.id === id);
    if (remote) return remote;
    const generated = generations.list().find((item) => item.id === id);
    if (!generated) throw new Error('Asset not found.');
    return {
      ...generated,
      source: 'edit',
      name: generated.sourceName,
      modified: Date.parse(generated.createdAt),
    };
  }
  async function assetGet(url, res) {
    const assetMatch = /^\/api\/assets\/([a-f0-9-]{32,36})$/.exec(url.pathname);
    if (assetMatch) {
      const id = assetMatch[1];
      const found =
        catalog.all().find((item) => item.id === id) ??
        cloud?.all().find((item) => item.id === id) ??
        generations
          .list()
          .map((row) => ({
            ...row,
            source: 'edit',
            name: row.sourceName,
            modified: Date.parse(row.createdAt),
          }))
          .find((item) => item.id === id);
      const asset = found && reviews ? reviews.decorate(found) : found;
      if (!asset) {
        json(res, 404, {ok: false, error: 'Asset not found.'});
        return true;
      }
      const media =
        asset.source === 'local'
          ? `/media/${id}`
          : asset.source === 'vm'
            ? asset.preview
              ? `/cloud/${id}/video`
              : null
            : asset.status === 'ready'
              ? `/generated/${id}`
              : null;
      json(res, 200, {ok: true, asset, media: asset.offline ? null : media});
      return true;
    }
    return false;
  }
  async function apiGet(url, res) {
    if (url.pathname === '/api/ingestion' && ingestion) {
      const offset = Number(url.searchParams.get('offset') || 0);
      if (!Number.isSafeInteger(offset) || offset < 0) throw new Error('Invalid offset.');
      json(res, 200, {
        ok: true,
        token,
        ...(await ingestion.read(
          url.searchParams.get('q') || '',
          offset,
          url.searchParams.get('source') || '',
        )),
      });
      return true;
    }
    if (url.pathname === '/api/indexing' && indexer) {
      json(res, 200, {ok: true, ...indexer.read()});
      return true;
    }
    if (url.pathname === '/api/moments' && moments) {
      json(res, 200, {ok: true, ...(await moments.search(url.searchParams.get('q') || ''))});
      return true;
    }
    if (url.pathname === '/api/frame-jobs' && frameJobs) {
      json(res, 200, {ok: true, jobs: frameJobs.list()});
      return true;
    }
    if (url.pathname === '/api/files' && filesLibrary) {
      json(res, 200, {ok: true, ...(await filesLibrary.read())});
      return true;
    }
    if (url.pathname === '/api/learning' && learning) {
      json(res, 200, {ok: true, report: await learning()});
      return true;
    }
    if (url.pathname === '/api/destinations' && destinations) {
      json(res, 200, await destinations.read());
      return true;
    }
    if (url.pathname === '/api/youtube' && cloud) {
      json(res, 200, await cloud.youtubeStatus());
      return true;
    }
    if (await assetGet(url, res)) return true;
    if (url.pathname === '/api/library') {
      json(res, 200, library(url));
      return true;
    }
    if (url.pathname === '/api/generations') {
      json(res, 200, {ok: true, items: generations.list()});
      return true;
    }
    if (url.pathname === '/api/status') {
      json(res, 200, {
        ok: true,
        release: contentRelease,
        local: catalog.statuses?.() ?? {devices: [catalog.status]},
        cloud: cloud?.status ?? null,
        transfers: cloud?.transfers?.() ?? [],
        camera: camera?.status ?? null,
        production: production?.status ?? null,
        generations: generations.list().map((row) => ({
          id: row.id,
          status: row.status,
          percent: row.status === 'ready' ? 100 : (row.percent ?? null),
          stage: row.stage ?? null,
          finishing: row.finishing ?? null,
          error: row.error ?? null,
        })),
      });
      return true;
    }
    return false;
  }
  async function mediaGet(req, res, url) {
    const frame = /^\/frames\/([a-f0-9-]{36})\/(contact\.jpg|frame-\d+\.(?:jpg|png))$/.exec(
      url.pathname,
    );
    if (frame && frameJobs) {
      const file = await frameJobs.artifact(frame[1], frame[2]);
      res.writeHead(200, {
        'Content-Type': file.endsWith('.png') ? 'image/png' : 'image/jpeg',
        'Cache-Control': 'private, max-age=3600',
      });
      res.end(req.method === 'HEAD' ? undefined : await readFile(file));
      return true;
    }
    const cloudMedia = /^\/cloud\/([a-f0-9-]{36})\/(video|thumbnail)$/.exec(url.pathname);
    if (cloudMedia && cloud) {
      await cloud.stream(req, res, cloudMedia[1], cloudMedia[2]);
      return true;
    }
    const thumb = /^\/thumbnail\/([a-f0-9]{32})$/.exec(url.pathname);
    if (thumb && previews) {
      const file = await previews.get(thumb[1]);
      res.writeHead(200, {'Content-Type': 'image/jpeg', 'Cache-Control': 'private, max-age=86400'});
      res.end(await readFile(file));
      return true;
    }
    const media = /^\/media\/([a-f0-9]{32})$/.exec(url.pathname);
    if (media) {
      await stream(req, res, await catalog.resolve(media[1]));
      return true;
    }
    const generated = /^\/generated\/([a-f0-9-]{36})$/.exec(url.pathname);
    if (generated) {
      await stream(req, res, await generations.resolve(generated[1]));
      return true;
    }
    return false;
  }
  return http.createServer(async (req, res) => {
    res.setHeader('X-Content-Type-Options', 'nosniff');
    res.setHeader('Referrer-Policy', 'no-referrer');
    res.setHeader(
      'Content-Security-Policy',
      "default-src 'self'; script-src 'self'; style-src 'self'; media-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
    );
    try {
      if (!hosts.has(req.headers.host)) {
        json(res, 403, {ok: false, error: 'Unrecognized host.'});
        return;
      }
      const url = new URL(req.url, 'http://firevault');
      if (await imageRoute({req, res, url})) return;
      if (req.method === 'GET' && url.pathname === '/api/workers') {
        json(res, 200, workerHost?.status() ?? {enabled: false, message: 'Worker host disabled'});
        return;
      }
      if (await workerNetworkRoute({req, res, url, workerHost, authorize, body, json, token}))
        return;
      if (await gradingRoute({req, res, url, directory: gradingDirectory, stream, json})) return;
      if (
        await gradeIntakeRoute({
          req,
          res,
          url,
          directory: gradeIntakeDirectory,
          authorize,
          json,
          token,
        })
      )
        return;
      if (await contextRoute({req, res, url, sourceContext, authorize, body, json, token})) return;
      if (await soundRoute({req, res, url, moments, json, catalog, libraryPolicy})) return;
      if (await purposeRoute({req, res, url, purposes, authorize, body, json, token})) return;
      if (
        await storyRoute({req, res, url, stories, catalog, frameJobs, authorize, body, json, token})
      )
        return;
      if (await qualityRoute({req, res, url, quality, authorize, body, json, token})) return;
      if (req.method === 'POST' && url.pathname === '/api/ingestion' && ingestion) {
        authorize(req);
        json(res, 200, {ok: true, ...(await ingestion.update(await body(req)))});
        return;
      }
      if (req.method === 'POST' && url.pathname === '/api/moments' && moments) {
        authorize(req);
        json(res, 200, {ok: true, ...(await moments.update(await body(req)))});
        return;
      }
      if (req.method === 'POST' && url.pathname === '/api/frame-jobs' && frameJobs) {
        authorize(req);
        json(res, 202, {ok: true, job: await frameJobs.add(await body(req))});
        return;
      }
      if (req.method === 'POST' && url.pathname.startsWith('/api/upload-sessions') && resumable) {
        authorize(req);
        const match = /^\/api\/upload-sessions\/([a-f0-9-]{36})\/(chunk|finish)$/.exec(
          url.pathname,
        );
        let result;
        if (url.pathname === '/api/upload-sessions')
          result = await resumable.begin(await body(req));
        else if (match?.[2] === 'chunk')
          result = await resumable.chunk(match[1], Number(url.searchParams.get('offset')), req);
        else if (match?.[2] === 'finish') result = await resumable.finish(match[1]);
        else throw new Error('Invalid upload session route.');
        json(res, 200, {ok: true, ...result});
        return;
      }
      if (req.method === 'POST' && url.pathname === '/api/review' && reviews) {
        authorize(req);
        json(res, 200, {ok: true, asset: await reviews.update(await body(req), findAsset)});
        return;
      }
      if (req.method === 'POST' && url.pathname === '/api/youtube/start' && cloud) {
        authorize(req);
        json(res, 200, await cloud.startYouTube());
        return;
      }
      if (req.method === 'POST' && url.pathname === '/api/cloud/import' && cloud && uploads) {
        authorize(req);
        const input = await body(req);
        const asset = await cloud.importVideo(input.id, uploads);
        json(res, 201, {ok: true, asset});
        return;
      }
      if (req.method === 'POST' && url.pathname === '/api/uploads' && uploads) {
        authorize(req);
        json(res, 201, {ok: true, ...(await uploads.receive(req, url.searchParams.get('name')))});
        return;
      }
      if (req.method === 'POST' && ['/api/plan', '/api/generations'].includes(url.pathname)) {
        await mutate(req, res, url);
        return;
      }
      if (!['GET', 'HEAD'].includes(req.method)) {
        json(res, 405, {ok: false, error: 'Method not allowed.'});
        return;
      }
      if ((await apiGet(url, res)) || (await mediaGet(req, res, url))) return;
      const page = pages[url.pathname];
      if (!page) {
        json(res, 404, {ok: false, error: 'Not found.'});
        return;
      }
      const types = {'.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css'};
      res.writeHead(200, {'Content-Type': types[path.extname(page)], 'Cache-Control': 'no-cache'});
      res.end(await readFile(path.join(uiRoot, page)));
    } catch (error) {
      if (!res.headersSent) json(res, 400, {ok: false, error: error.message});
      else res.destroy();
    }
  });
}
