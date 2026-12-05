export function momentDraftLink(moment) {
  const start = Math.max(0, moment.start - 5);
  const end = Math.min(moment.end + 5, start + 120);
  return (
    '/?' +
    new URLSearchParams({
      asset: moment.assetId,
      revision: moment.identity,
      start: start.toFixed(3),
      end: end.toFixed(3),
    })
  );
}

export function draftRange(params, asset, duration) {
  if (asset.source !== 'local' || asset.offline)
    throw new Error('This draft requires an available local source.');
  if (!params.get('revision') || params.get('revision') !== asset.review?.identity)
    throw new Error('Source revision changed; search again before drafting.');
  const start = Number(params.get('start')),
    requestedEnd = Number(params.get('end'));
  if (
    !params.get('start') ||
    !params.get('end') ||
    !Number.isFinite(start) ||
    !Number.isFinite(requestedEnd) ||
    start < 0 ||
    requestedEnd <= start ||
    requestedEnd - start > 120 ||
    !Number.isFinite(duration) ||
    duration <= start
  )
    throw new Error('Choose a valid draft range within this source.');
  return {start, end: Math.min(requestedEnd, duration)};
}

export async function openLinkedMoment({search, api, openVideo, ui}) {
  const params = new URLSearchParams(search),
    id = params.get('asset');
  if (!id || !/^[a-f0-9-]{32,36}$/.test(id)) return;
  const {asset} = await api(`/api/assets/${id}`);
  const hasRange = params.has('start') || params.has('end');
  if (hasRange) draftRange(params, asset, Number.MAX_SAFE_INTEGER);
  openVideo(asset);
  if (!hasRange) return;
  const player = ui('player'),
    controller = new AbortController();
  const options = {once: true, signal: controller.signal};
  player.ownerDocument.addEventListener('firevault:asset', () => controller.abort(), options);
  const apply = () => {
    try {
      const range = draftRange(params, asset, player.duration);
      player.currentTime = range.start;
      ui('prompt').value = `clip ${range.start} to ${Number(range.end.toFixed(3))}`;
      ui('editStatus').textContent =
        'Draft range loaded with surrounding context. Adjust it, then review the plan before rendering.';
    } catch (error) {
      ui('editStatus').textContent = error.message;
    } finally {
      controller.abort();
    }
  };
  if (player.readyState >= 1) apply();
  else player.addEventListener('loadedmetadata', apply, options);
  player.addEventListener('error', () => controller.abort(), options);
}
