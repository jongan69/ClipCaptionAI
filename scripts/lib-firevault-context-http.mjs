export async function contextRoute({req, res, url, sourceContext, authorize, body, json, token}) {
  if (!sourceContext || url.pathname !== '/api/footage-search') return false;
  if (req.method === 'GET') {
    const result = await sourceContext.search({
      query: url.searchParams.get('q') || '',
      offset: Number(url.searchParams.get('offset') || 0),
      corrections: url.searchParams.get('corrections') || 'all',
    });
    json(res, 200, {ok: true, token, ...result});
  } else if (req.method === 'POST') {
    authorize(req);
    json(res, 200, {ok: true, context: await sourceContext.update(await body(req))});
  } else throw new Error('Unsupported footage search method');
  return true;
}
