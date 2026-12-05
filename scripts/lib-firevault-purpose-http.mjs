export async function purposeRoute({req, res, url, purposes, authorize, body, json, token}) {
  if (!purposes || url.pathname !== '/api/selects') return false;
  if (req.method === 'GET') {
    const data = await purposes.read({
      category: url.searchParams.get('category') || 'all',
      query: url.searchParams.get('q') || '',
      offset: Number(url.searchParams.get('offset') || 0),
      includeAvoided: url.searchParams.get('includeAvoided') === 'true',
    });
    json(res, 200, {ok: true, token, ...data});
    return true;
  }
  if (req.method === 'POST') {
    authorize(req);
    json(res, 200, {ok: true, item: await purposes.update(await body(req))});
    return true;
  }
  throw new Error('Unsupported selects method');
}
