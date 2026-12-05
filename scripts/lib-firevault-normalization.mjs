// Only explicit signal metadata selects HDR conversion. No camera-brand/profile guesses.
export function normalizationPlan(meta, evidence, identity) {
  if (evidence && evidence.identity !== identity)
    throw new Error('Source profile evidence is stale; re-audit before rendering.');
  if (['error', 'source-changed', 'conflicting-evidence'].includes(evidence?.status))
    throw new Error('Resolve source profile evidence before rendering.');
  const dolby =
    evidence?.dolbyVision ||
    (meta.side_data_list ?? []).some((s) => /dovi|dolby vision/i.test(s.side_data_type ?? ''));
  if (dolby)
    throw new Error(
      'Dolby Vision requires a verified profile-specific normalization transform. Original preserved.',
    );
  const hdr = ['smpte2084', 'arib-std-b67'].includes(meta.color_transfer);
  if (!hdr) return null;
  const supported = {
    color_primaries: ['bt2020', 'bt709', 'smpte432'],
    color_space: ['bt2020nc', 'bt709'],
    color_range: ['tv', 'pc'],
  };
  for (const [key, values] of Object.entries(supported)) {
    if (!values.includes(meta[key]))
      throw new Error(
        `HDR normalization requires explicit supported ${key}; no default was guessed.`,
      );
  }
  return {
    version: 1,
    method: 'linear-light-hable-v1',
    inputTransfer: meta.color_transfer,
    inputPrimaries: meta.color_primaries,
    inputMatrix: meta.color_space,
    inputRange: meta.color_range,
    outputProfile: 'rec709',
    sourceIdentity: identity,
    reviewRequired: true,
    filter: `zscale=pin=${meta.color_primaries}:tin=${meta.color_transfer}:min=${meta.color_space}:rin=${meta.color_range}:t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=limited,format=yuv420p`,
    outputArgs: [
      '-color_primaries',
      'bt709',
      '-color_trc',
      'bt709',
      '-colorspace',
      'bt709',
      '-color_range',
      'tv',
    ],
  };
}
