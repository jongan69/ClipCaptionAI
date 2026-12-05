import {readFile} from 'node:fs/promises';
export async function qualityRoute({req, res, url, quality, authorize, body, json, token}) {
  if (!quality) return false;
  if (req.method === 'GET' && url.pathname === '/api/quality') {
    const offset = Number(url.searchParams.get('offset') || 0);
    if (!Number.isSafeInteger(offset) || offset < 0) throw new Error('Invalid offset');
    json(res, 200, {
      ok: true,
      token,
      ...(await quality.read(url.searchParams.get('q') || '', offset)),
    });
    return true;
  }
  if (
    req.method === 'POST' &&
    ['/api/quality/review', '/api/quality/preview'].includes(url.pathname)
  ) {
    authorize(req);
    const input = await body(req);
    const result = url.pathname.endsWith('/review')
      ? await quality.review(input)
      : await quality.preview(input);
    json(res, 200, {ok: true, ...result});
    return true;
  }
  const match = /^\/quality-preview\/([a-f0-9]{64}\.jpg)$/.exec(url.pathname);
  if (req.method === 'GET' && match) {
    const bytes = await readFile(quality.image(match[1]));
    res.writeHead(200, {'Content-Type': 'image/jpeg', 'Cache-Control': 'private, max-age=86400'});
    res.end(bytes);
    return true;
  }
  return false;
}
