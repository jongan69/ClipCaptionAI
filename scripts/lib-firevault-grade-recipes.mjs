import {reviewIdentity} from './lib-firevault-review.mjs';
import {colorPlan} from './lib-firevault-finishing-plan.mjs';
import {normalizationPlan} from './lib-firevault-normalization.mjs';
export function gradeRecipe(asset, evidence, screening, review, looks) {
  const identity = reviewIdentity(asset);
  const holds = [];
  const current = evidence?.identity === identity;
  const screened = screening?.identity === identity && screening.status === 'ready';
  let input = {status: 'blocked', reason: 'Verified recording profile required', filter: null};
  if (asset.offline) holds.push('Source is offline');
  if (!current) holds.push('Source evidence missing or stale');
  else if (evidence.status !== 'embedded-evidence')
    holds.push('Recording profile is unverified or conflicting');
  else if (evidence.dolbyVision) holds.push('Dolby Vision normalization needs qualification');
  else if (evidence.profile === 'rec709')
    input = {status: 'verified-sdr', profile: 'rec709', filter: null};
  else if (['hlg', 'pq'].includes(evidence.profile) && screened) {
    try {
      const plan = normalizationPlan(screening.report.video, evidence, identity);
      if (!plan) throw new Error('Screening metadata does not confirm HDR transfer');
      input = {status: 'normalization-candidate', ...plan};
    } catch (error) {
      holds.push(error.message);
    }
  } else holds.push('A source-specific verified input transform is required');
  if (!screened)
    holds.push(
      screening?.status === 'failed' ? 'Color screening failed' : 'Current color screening pending',
    );
  // Encoded log/HDR luminance is not a valid basis for an SDR exposure correction.
  const balance =
    input.status === 'verified-sdr' && screened
      ? colorPlan({
          evidence,
          review,
          identity,
          samples: screening.report.samples.map((s) => ({
            mean: s.meanLuma ?? s.mean_luma,
            dark: s.darkFraction ?? s.dark_fraction,
            bright: s.brightFraction ?? s.bright_fraction,
          })),
        })
      : {status: 'needs-normalized-visual-review', filter: null};
  if (balance.status.startsWith('needs-'))
    holds.push(balance.reason || 'Review exposure and white balance after normalization');
  if (input.status === 'blocked' && !holds.length) holds.push(input.reason);
  return {
    version: 1,
    assetId: asset.id,
    identity,
    originalFilename: asset.name,
    relative: asset.relative,
    camera: evidence?.source || 'unidentified',
    profile: evidence?.profile || 'unverified',
    settings: current ? evidence.acquisition || null : null,
    status: holds.length ? 'held' : 'preview-candidate',
    holds,
    nodes: [
      {name: 'Input normalization', ...input},
      {name: 'Exposure and balance', ...balance},
      {name: 'Creative look', status: 'choose-and-review', alternatives: looks},
      {name: 'Output', profile: 'SDR Rec.709', status: 'review-required'},
    ],
    review: {
      approved: false,
      required: [
        'source profile',
        'white balance',
        'exposure',
        'skin and highlights',
        'shot continuity',
      ],
    },
    nativePowerGrade: {
      status: 'not-exported',
      reason:
        'Requires a verified Resolve node graph and native export; this JSON is not a DRX file',
    },
    originalsModified: false,
  };
}
