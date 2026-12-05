// Conservative technical finishing; no automatic creative or publication approval.
const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted.length ? sorted[Math.floor(sorted.length / 2)] : 0;
};
const percentile = (values, p) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] : 0;
};
export function motionEvidence(csv) {
  const rows = csv
    .trim()
    .split('\n')
    .slice(1)
    .map((line) => line.split(',').map(Number));
  if (
    rows.length < 15 ||
    rows.length > 2000 ||
    rows.some((r) => r.length !== 12 || r.some((v) => !Number.isFinite(v)))
  )
    return {reliable: false, reason: 'Insufficient or invalid motion measurements'};
  const jitter = rows.slice(1).map((r, i) => Math.hypot(r[0] - rows[i][0], r[3] - rows[i][3]));
  const saturated =
    rows.filter((r) => Math.abs(r[0]) >= 15.5 || Math.abs(r[3]) >= 15.5).length / rows.length;
  const rotation = percentile(
    rows.map((r) => Math.abs(r[6])),
    0.95,
  );
  return {
    reliable: saturated <= 0.02 && rotation <= 0.01,
    reason:
      saturated > 0.02 || rotation > 0.01
        ? 'Large movement or rotation needs manual stabilization'
        : null,
    frames: rows.length,
    jitter: percentile(jitter, 0.9),
    correctionX: percentile(
      rows.map((r) => Math.abs(r[2])),
      0.99,
    ),
    correctionY: percentile(
      rows.map((r) => Math.abs(r[5])),
      0.99,
    ),
  };
}
export function colorPlan({evidence, review, identity, samples}) {
  if (evidence && evidence.identity !== identity)
    return {status: 'needs-profile-review', reason: 'Source evidence is stale', filter: null};
  if (['error', 'source-changed', 'conflicting-evidence'].includes(evidence?.status))
    return {
      status: 'needs-profile-review',
      reason: 'Source audit must be resolved first',
      filter: null,
    };
  if (
    evidence?.dolbyVision ||
    (evidence?.signal && !['bt709', 'untagged'].includes(evidence.signal)) ||
    /log|hlg|pq|conflicting/i.test(`${evidence?.profile} ${evidence?.reportedProfile}`)
  )
    return {
      status: 'needs-normalization',
      reason: 'An exact verified input transform is required',
      filter: null,
    };
  const c =
    review?.identity === identity && review.correction?.decision === 'accepted'
      ? review.correction
      : null;
  if (c) {
    const valid =
      c.inputProfile === 'rec709' &&
      [
        [c.brightness, -0.2, 0.2],
        [c.contrast, 0.5, 1.5],
        [c.saturation, 0, 2],
        [c.gamma, 0.5, 2],
      ].every(([v, lo, hi]) => Number.isFinite(v) && v >= lo && v <= hi);
    if (!valid) throw new Error('Saved color correction is invalid');
    return {
      status: 'applied-approved-recipe',
      filter: `eq=brightness=${c.brightness}:contrast=${c.contrast}:saturation=${c.saturation}:gamma=${c.gamma}`,
    };
  }
  if (evidence?.profile !== 'rec709' || evidence.status !== 'embedded-evidence')
    return {
      status: 'needs-profile-review',
      reason: 'Rec.709 signal tags alone do not identify the recording profile',
      filter: null,
    };
  if (
    samples.length < 3 ||
    samples.some(
      (s) =>
        ![s.mean, s.dark, s.bright].every(Number.isFinite) ||
        s.dark < 0 ||
        s.bright < 0 ||
        s.dark > 0.15 ||
        s.bright > 0.05 ||
        s.mean < 45 ||
        s.mean > 200,
    )
  )
    return {
      status: 'needs-lighting-review',
      reason: 'Preserve intentional low light or highlights; no automatic exposure lift',
      filter: null,
    };
  const means = samples.map((s) => s.mean);
  // A shared gamma cannot safely balance a lighting transition or mixed-shot edit.
  // This is a review threshold, not a claim about the scene's intended exposure.
  if (Math.max(...means) - Math.min(...means) > 60)
    return {
      status: 'needs-lighting-review',
      reason: 'Lighting varies across samples; review and balance individual shots',
      filter: null,
    };
  const mean = median(means);
  const gamma = mean < 85 ? 1.08 : mean > 165 ? 0.95 : 1;
  return {
    status: gamma === 1 ? 'unchanged' : 'applied-conservative-balance',
    filter: gamma === 1 ? null : `eq=gamma=${gamma}`,
    gamma,
  };
}
export function stabilizationPlan(motion, {streamOverlay = false, width = 640, height} = {}) {
  if (streamOverlay) return {status: 'preserved-stream-overlay', apply: false};
  if (!motion.reliable) return {status: 'needs-motion-review', reason: motion.reason, apply: false};
  if (motion.jitter < 2) return {status: 'not-needed', apply: false};
  if (
    !Number.isFinite(height) ||
    motion.correctionX > width * 0.025 ||
    motion.correctionY > height * 0.025
  )
    return {
      status: 'needs-motion-review',
      reason: 'Correction exceeds the bounded crop margin',
      apply: false,
    };
  return {status: 'candidate', apply: true, cropPerEdge: 0.04};
}
export function candidateImproves(before, after, colorBefore, colorAfter) {
  return (
    after.reliable &&
    after.jitter <= before.jitter * 0.8 &&
    colorAfter.length >= 3 &&
    colorBefore.length === colorAfter.length &&
    colorAfter.every(
      (s, i) =>
        s.borderDark <= colorBefore[i].borderDark + 0.02 &&
        s.bright <= colorBefore[i].bright + 0.01,
    )
  );
}
