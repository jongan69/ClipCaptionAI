// Accounting is deliberately separate from identification: missing metadata is a result.
const acquisitionFields = [
  'lens',
  'focalLength',
  'aperture',
  'shutter',
  'iso',
  'exposureIndex',
  'whiteBalanceKelvin',
  'whiteBalanceTint',
];
export function accountLocalAsset(asset, proof, scope) {
  const stale = Boolean(proof && proof.identity !== asset.identity);
  const disposition = assetDisposition(proof, scope, stale);
  const current = proof && !stale && disposition === 'audited';
  return {
    id: asset.id,
    relative: asset.relative,
    root: scope.root,
    disposition,
    camera: current ? proof.source : 'unverified',
    cameraEvidence: current ? proof.evidence : 'none',
    profile: current ? proof.profile : 'unverified',
    reportedProfile: current ? proof.reportedProfile : 'unverified',
    missingAcquisition: current
      ? acquisitionFields.filter((name) => proof.acquisition?.[name]?.status !== 'recorded')
      : ['audit-needed'],
  };
}

function assetDisposition(proof, scope, stale) {
  let disposition = 'pending-audit';
  if (scope.excluded) disposition = 'archive-excluded';
  else if (!scope.online) disposition = 'offline-cached';
  else if (stale || proof?.status === 'source-changed') disposition = 'source-changed';
  else if (proof?.status === 'error' || proof?.acquisitionAudit?.status === 'error')
    disposition = 'audit-error';
  else if (proof?.acquisitionAudit?.status === 'complete') disposition = 'audited';
  return disposition;
}

export function summarizeAccounting(rows) {
  const dispositions = {},
    cameras = {},
    profiles = {},
    missingFields = {};
  for (const row of rows) {
    dispositions[row.disposition] = (dispositions[row.disposition] ?? 0) + 1;
    cameras[row.camera] = (cameras[row.camera] ?? 0) + 1;
    profiles[row.profile] = (profiles[row.profile] ?? 0) + 1;
    for (const name of row.missingAcquisition) missingFields[name] = (missingFields[name] ?? 0) + 1;
  }
  return {
    total: rows.length,
    dispositions,
    cameras,
    profiles,
    missingFields,
    accountingComplete: !rows.some((row) => row.disposition === 'pending-audit'),
    identificationComplete:
      rows.length > 0 &&
      rows.every(
        (row) =>
          row.disposition === 'audited' &&
          row.cameraEvidence === 'embedded' &&
          typeof row.profile === 'string' &&
          !['unverified', 'conflicting'].includes(row.profile) &&
          !row.profile?.startsWith('unrecognized:') &&
          !row.missingAcquisition.length,
      ),
  };
}
