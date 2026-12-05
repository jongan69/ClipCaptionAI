const fail = (message) => {
  throw Object.assign(new Error(message), {status: 422});
};
export const canonicalQualityVersion = 'firevault-quality/1';
export function qualityFlags(report) {
  const flags = ['human-review-required'];
  if (report.samples.some((s) => s.darkFraction > 0.25)) flags.push('large-dark-areas');
  if (report.samples.some((s) => s.brightFraction > 0.1)) flags.push('large-bright-areas');
  const transfer = report.video.color_transfer;
  flags.push(
    ['smpte2084', 'arib-std-b67'].includes(transfer)
      ? 'hdr-transform-required'
      : transfer === 'bt709'
        ? 'verify-picture-profile-even-with-bt709-tags'
        : 'input-profile-unverified',
  );
  return flags;
}
export function canonicalQuality(report) {
  if (report.algorithmVersion !== 1) fail('Quality algorithm version mismatch');
  for (const [i, fraction] of [0.1, 0.5, 0.9].entries()) {
    const expected = Math.min(report.duration * fraction, Math.max(0, report.duration - 1));
    if (Math.abs(report.samples[i].seconds - expected) > 0.001)
      fail('Quality sample timing mismatch');
  }
  if (JSON.stringify([...report.flags].sort()) !== JSON.stringify(qualityFlags(report).sort()))
    fail('Quality threshold flags mismatch');
  return report;
}
export function validateTranscript(body, job) {
  const p = body.payload;
  if (
    !Number.isFinite(body.durationSeconds) ||
    body.durationSeconds <= 0 ||
    body.durationSeconds > job.limits.maxDurationSeconds
  )
    fail('Invalid transcript duration');
  if (
    !p ||
    p.status !== 'ready' ||
    p.error !== null ||
    typeof p.model !== 'string' ||
    p.model.length > 200 ||
    !Array.isArray(p.segments) ||
    p.segments.length > 20000
  )
    fail('Invalid transcript payload');
  let previous = -1;
  for (const s of p.segments) {
    if (
      !Number.isFinite(s.start) ||
      !Number.isFinite(s.end) ||
      s.start < 0 ||
      s.start < previous ||
      s.end <= s.start ||
      s.end > body.durationSeconds + 0.05 ||
      typeof s.text !== 'string' ||
      s.text.length > 4000
    )
      fail('Invalid transcript segment');
    previous = s.start;
  }
  return p;
}
