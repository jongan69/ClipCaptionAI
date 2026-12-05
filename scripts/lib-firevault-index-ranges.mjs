// Successful speech ranges are coverage; verified silent sources need no speech work.
export function transcriptRanges(jobs, assetId, identity, duration, includeSilent = true) {
  return jobs
    .filter(
      (job) =>
        job.assetId === assetId &&
        job.identity === identity &&
        job.status === 'ready' &&
        (job.report?.transcript?.status === 'ready' ||
          (includeSilent && job.report?.transcript?.status === 'no-audio')),
    )
    .map((job) => job.range ?? {start: 0, end: job.report.duration})
    .filter(
      (range) =>
        Number.isFinite(range.start) &&
        Number.isFinite(range.end) &&
        range.start >= 0 &&
        range.end > range.start &&
        range.end <= duration,
    )
    .sort((a, b) => a.start - b.start);
}

export function nextIndexRange(ranges, duration, limit) {
  let cursor = 0;
  for (const range of ranges) {
    if (range.start > cursor + 0.001)
      return {start: cursor, end: Math.min(cursor + limit, range.start)};
    cursor = Math.max(cursor, range.end);
  }
  return cursor >= duration - 0.001
    ? null
    : {start: cursor, end: Math.min(cursor + limit, duration)};
}

export function rangeSamples(range, count) {
  return Array.from(
    {length: count},
    (_, i) => range.start + ((range.end - range.start) * (i + 0.5)) / count,
  );
}
