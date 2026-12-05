import {reviewIdentity} from './lib-firevault-review.mjs';
import {transcriptRanges, nextIndexRange} from './lib-firevault-index-ranges.mjs';
export function indexingCoverage(assets, jobs) {
  const rows = assets.map((asset) => {
    const identity = reviewIdentity(asset);
    const current = jobs.filter((j) => j.assetId === asset.id && j.identity === identity);
    const duration = current.find((j) => j.report?.duration)?.report.duration;
    const ranges = duration ? transcriptRanges(current, asset.id, identity, duration) : [];
    let covered = 0,
      cursor = 0;
    for (const r of ranges) {
      covered += Math.max(0, r.end - Math.max(cursor, r.start));
      cursor = Math.max(cursor, r.end);
    }
    const phase = asset.offline
      ? 'offline'
      : duration && nextIndexRange(ranges, duration, 1800) === null
        ? 'complete'
        : covered
          ? 'partial'
          : current.some((j) => j.status === 'failed' || j.report?.transcript?.status === 'failed')
            ? 'failed'
            : 'unprocessed';
    return {
      assetId: asset.id,
      name: asset.name,
      phase,
      duration: duration ?? null,
      transcribedSeconds: current.some((j) => j.report?.transcript?.status === 'no-audio')
        ? 0
        : covered,
      inspectedSeconds: covered,
      audioAbsent: current.some(
        (j) => j.status === 'ready' && j.report?.transcript?.status === 'no-audio',
      ),
      percent: duration ? Math.floor((covered / duration) * 100) : null,
    };
  });
  return {
    assets: rows.length,
    complete: rows.filter((r) => r.phase === 'complete').length,
    silent: rows.filter((r) => r.audioAbsent).length,
    partial: rows.filter((r) => r.phase === 'partial').length,
    unprocessed: rows.filter((r) => r.phase === 'unprocessed').length,
    offline: rows.filter((r) => r.phase === 'offline').length,
    failed: rows.filter((r) => r.phase === 'failed').length,
    knownDurationSeconds: rows.reduce((sum, r) => sum + (r.duration || 0), 0),
    transcribedSeconds: rows.reduce((sum, r) => sum + r.transcribedSeconds, 0),
    rows,
  };
}
export function fairIndexOrder(candidates, jobs, priority) {
  const last = new Map();
  for (const job of jobs)
    last.set(job.assetId, Math.max(last.get(job.assetId) || 0, Date.parse(job.createdAt) || 0));
  return [...candidates].sort(
    (a, b) =>
      Number(b.id === priority) - Number(a.id === priority) ||
      (last.get(a.id) || 0) - (last.get(b.id) || 0) ||
      (b.ingestedAt || '').localeCompare(a.ingestedAt || '') ||
      b.modified - a.modified,
  );
}
