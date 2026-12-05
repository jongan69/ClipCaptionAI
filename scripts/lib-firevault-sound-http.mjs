import {curateLibrary} from './lib-firevault-policy.mjs';
import {soundCandidates} from './lib-firevault-sounds.mjs';
export async function soundRoute({req, res, url, moments, json, catalog, libraryPolicy}) {
  if (!moments || url.pathname !== '/api/sounds') return false;
  if (req.method !== 'GET') {
    json(res, 405, {ok: false, error: 'Sound discovery is read-only'});
    return true;
  }
  const evidence = await moments.search('', {unlimited: true});
  const allowed = new Set(
    curateLibrary(catalog.all(), libraryPolicy).items.map((asset) => asset.id),
  );
  const results = soundCandidates(
    evidence.items.filter((row) => allowed.has(row.assetId)),
    {
      query: url.searchParams.get('q') || '',
      category: url.searchParams.get('category') || 'all',
      offset: Number(url.searchParams.get('offset') || 0),
    },
  );
  json(res, 200, {ok: true, ...results, coverage: evidence.coverage});
  return true;
}
