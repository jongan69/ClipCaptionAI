// Transitional view contract for the Rust library: grouping never removes assets.
const cleanName = (name) => name.replace(/^[a-f0-9-]{36}-/i, '').replace(/\.[^.]+$/, '');
const withheld =
  /\b(?:proxy|salvage|test|not for upload|black screen|broken|priming|silent|video only)\b/i;
export function reviewCandidate(item) {
  const review = item.review?.stale ? null : item.review;
  if (
    ['raw', 'proxy'].includes(review?.role) ||
    ['shortlisted', 'rejected'].includes(review?.decision)
  )
    return false;
  if (item.offline || item.mediaRemoved || withheld.test(item.name)) return false;
  if (/review[-_ ]source/i.test(item.name)) return false;
  if (item.source === 'edit') return item.status === 'ready';
  if (item.source === 'vm')
    return (
      Boolean(item.preview?.endsWith('/video')) &&
      item.status === 'completed' &&
      !item.librarySource &&
      !item.publishedVerified
    );
  if (review?.role === 'edit') return true;
  const text = `${item.folder}/${item.name}`;
  if (
    /Episodes|Cold Storage|Backups/i.test(item.folder) &&
    !/clip|short|reel|review draft/i.test(item.name)
  )
    return false;
  return (
    !/\b(?:master|full episode)\b/i.test(item.name) &&
    /(?:Short Videos|Roadrunner Clipping Work|FireVault\/Uploads|shorts?|reels?|review draft)/i.test(
      text,
    ) &&
    /(?:edit|draft|caption|short|reel|compilation|[-_ ]v\d+|final)/i.test(text)
  );
}
export function versionKey(item) {
  if (item.story) return `story:${item.id}`;
  if (item.source === 'edit')
    return item.sourceId && item.plan
      ? `generation:${item.sourceId}:${JSON.stringify(item.plan)}`
      : `asset:${item.id}`;
  const yt = item.youtube;
  if (yt && Number.isFinite(yt.start) && Number.isFinite(yt.end))
    return `youtube:${yt.id}:${yt.start}:${yt.end}`;
  // Name-based associations are suggestions, never exact-duplicate claims.
  const name = cleanName(item.name);
  if (!/[-_ ]v\d+\b/i.test(name)) return `asset:${item.id}`;
  return `suggested:${item.source}:${name
    .replace(/[-_ ]v\d+\b.*$/i, '')
    .trim()
    .toLowerCase()}`;
}
export function organizeReview(items) {
  const groups = new Map();
  for (const item of items.filter(reviewCandidate)) {
    const key = versionKey(item);
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(item);
  }
  const rows = [...groups.entries()].map(([key, versions]) => ({
    ...versions[0],
    reviewLabel: 'Review needed · approval not established',
    groupBasis: key.startsWith('suggested:')
      ? 'Suggested versions · title match'
      : 'Source lineage',
    versions: versions.length > 1 ? versions : [],
  }));
  // Round-robin source folders so one export batch does not fill the first page.
  const buckets = new Map();
  for (const row of rows) {
    const key = row.youtube?.id || row.folder || row.location;
    if (!buckets.has(key)) buckets.set(key, []);
    buckets.get(key).push(row);
  }
  const result = [];
  while (result.length < rows.length)
    for (const bucket of buckets.values()) if (bucket.length) result.push(bucket.shift());
  return {items: result, candidateCount: items.filter(reviewCandidate).length};
}
