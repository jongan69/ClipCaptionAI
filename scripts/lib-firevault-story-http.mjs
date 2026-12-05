import {indexingCoverage} from './lib-firevault-coverage.mjs';
export async function storyRoute({
  req,
  res,
  url,
  stories,
  catalog,
  frameJobs,
  authorize,
  body,
  json,
  token,
}) {
  if (!stories) return false;
  if (req.method === 'GET' && url.pathname === '/api/coverage') {
    const coverage = indexingCoverage(catalog.all(), frameJobs.list());
    const offset = Number(url.searchParams.get('offset') || 0);
    if (!Number.isSafeInteger(offset) || offset < 0) throw new Error('Invalid coverage offset');
    json(res, 200, {ok: true, ...coverage, rows: coverage.rows.slice(offset, offset + 100)});
    return true;
  }
  if (req.method === 'GET' && url.pathname === '/api/stories') {
    json(res, 200, {
      ok: true,
      token,
      stories: stories.list(),
      metrics: stories.metrics?.() ?? null,
    });
    return true;
  }
  const actions = {
    '/api/stories/search': 'search',
    '/api/stories/plan': 'plan',
    '/api/stories/render': 'render',
    '/api/stories/revise': 'revise',
  };
  if (req.method !== 'POST' || !actions[url.pathname]) return false;
  authorize(req);
  const input = await body(req);
  const result = url.pathname.endsWith('/search')
    ? await stories.search(input.prompt, input.purpose)
    : await stories[actions[url.pathname]](input);
  json(res, 200, {ok: true, result});
  return true;
}
