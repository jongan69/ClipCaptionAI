import {readFile} from 'node:fs/promises';
import path from 'node:path';

export async function readSourceEvidence(directory) {
  try {
    const data = JSON.parse(await readFile(path.join(directory, 'source-evidence.json'), 'utf8'));
    if (
      data.version !== 1 ||
      !data.assets ||
      typeof data.assets !== 'object' ||
      Array.isArray(data.assets)
    )
      throw new Error('Unsupported source-profile evidence');
    return data.assets;
  } catch (error) {
    if (error.code === 'ENOENT') return {};
    throw error;
  }
}

export function assertSourceColorCorrection(evidence, identity) {
  if (!evidence) return;
  if (evidence.identity !== identity)
    throw new Error('Source-profile evidence is stale; re-audit before correction');
  if (evidence.status === 'error' || evidence.status === 'source-changed')
    throw new Error('Resolve source-profile audit failure before correction');
  if (evidence.signal && !['bt709', 'untagged'].includes(evidence.signal))
    throw new Error('Non-Rec.709 transfer requires verified normalization before SDR balancing');
  if (
    evidence.dolbyVision ||
    ['hlg', 'pq', 'conflicting'].includes(evidence.profile) ||
    /log/i.test(evidence.reportedProfile)
  )
    throw new Error(
      'Source profile requires verified normalization; SDR balancing cannot substitute for a log/HDR transform',
    );
}

const canonical = (value) => {
  const text = String(value)
    .toLowerCase()
    .replace(/[ ._-]/g, '');
  const profiles = {
    rec709: 'rec709',
    slog2: 'sony-slog2',
    slog3: 'sony-slog3',
    cine3: 'sony-cine3',
    scinetone: 'sony-scinetone',
    dlog: 'dji-dlog',
    dlogm: 'dji-dlog-m',
    dlog2: 'dji-dlog2',
    rec2100hlg: 'hlg',
    hlg: 'hlg',
    pq: 'pq',
  };
  return profiles[text] ?? `unrecognized:${String(value)}`;
};
function cameraIdentity(tags, evidence) {
  const sidecar = evidence.flatMap((e) => e.fields ?? []).find((f) => f.modelName);
  const apple = tags['com.apple.quicktime.model'];
  const encoder = tags.encoder ?? '';
  const model = apple ?? tags['com.dji.camera.CameraModel'] ?? sidecar?.modelName ?? '';
  const text = `${model} ${encoder}`;
  let source = 'unidentified';
  if (/OsmoAction6/i.test(text)) source = 'Action 6';
  else if (/OsmoPocket4P/i.test(text)) source = 'Pocket 4P';
  else if (/iPhone/i.test(text)) source = 'iPhone';
  else if (/ILCE-6700/i.test(text)) source = 'Sony a6700';
  else if (/ILCE-7M3/i.test(text)) source = 'Sony a7 III';
  else if (model) source = model;
  return {
    source,
    model,
    evidence:
      apple || tags['com.dji.camera.CameraModel'] || /Osmo/i.test(encoder)
        ? 'embedded'
        : sidecar
          ? 'sidecar-needs-association-review'
          : 'none',
  };
}
function handling(profile, dolby, streamHint, signal) {
  if (profile === 'conflicting') return 'Hold color correction; resolve contradictory metadata.';
  if (dolby)
    return 'Preserve Dolby Vision original; validate a color-managed SDR preview and export. Do not apply a camera LUT.';
  if (profile === 'hlg' || profile === 'pq')
    return 'Preserve HDR original; use a validated HDR-to-SDR transform for SDR delivery, then review highlights and skin tones.';
  if (/log/.test(profile))
    return 'Confirm recording gamma AND gamut; use the exact matching transform once. Never substitute another log curve.';
  if (profile === 'sony-cine3')
    return 'Confirm gamut; use restrained manual grading. Do not apply an S-Log LUT.';
  if (profile === 'sony-scinetone' || profile === 'rec709')
    return 'No log conversion; review exposure, white balance and clipping before creative adjustments.';
  if (streamHint && signal === 'bt709')
    return 'Treat as an encoded SDR stream, not raw camera log. Preserve the existing look; review range and overlays before restrained corrections.';
  if (streamHint)
    return `Stream transfer is ${signal}; validate transfer, matrix and range from the source. Do not apply a camera LUT or blindly relabel it Rec.709.`;
  return 'Keep the original look. Recording profile is unverified; inspect original metadata or recording settings before any technical transform.';
}
export function classifySourceEvidence(row) {
  const tags = row.tags ?? {},
    video = row.video ?? [],
    evidence = row.evidence ?? [];
  const camera = cameraIdentity(tags, evidence);
  const gamma = Object.entries(tags)
    .filter(([key]) => /gamma/i.test(key))
    .map(([, value]) => canonical(value));
  const sidecarGamma = evidence
    .flatMap((e) => e.fields ?? [])
    .filter((f) => f.field === 'CaptureGammaEquation')
    .map((f) => canonical(f.value));
  const transfers = [...new Set(video.map((v) => v.color_transfer).filter(Boolean))];
  const hdr = transfers.flatMap((v) =>
    v === 'arib-std-b67' ? ['hlg'] : v === 'smpte2084' ? ['pq'] : [],
  );
  const dolby = video.some((v) =>
    (v.side_data_list ?? []).some((s) => /dovi|dolby vision/i.test(s.side_data_type ?? '')),
  );
  const embedded = [...new Set([...gamma, ...hdr])];
  const all = [...new Set([...embedded, ...sidecarGamma])];
  const conflicting = all.length > 1;
  const profile = conflicting ? 'conflicting' : (embedded[0] ?? 'unverified');
  const reportedProfile = all.join(', ') || 'unrecorded';
  const streamHint = /(?:^|[/ _-])(kick|tiktok|twitch|stream|livestream)(?:[/ _-]|$)/i.test(
    row.relative ?? '',
  );
  const phoneHint = /(?:^|\/)iphone(?:\/|$)/i.test(row.relative ?? '');
  const derivativeHint = /(?:^|\/)(?:exports?|renders?|prox(?:y|ies))(?:\/|$)/i.test(
    row.relative ?? '',
  );
  const sourceHint =
    camera.source !== 'unidentified'
      ? camera.source
      : derivativeHint
        ? 'edit/proxy (path hint)'
        : streamHint
          ? 'stream (path hint)'
          : phoneHint
            ? 'iPhone (path hint)'
            : 'unidentified';
  const signal = transfers.join(', ') || 'untagged';
  return {
    ...camera,
    sourceHint,
    profile,
    reportedProfile,
    acquisition: acquisitionEvidence(row),
    acquisitionAudit: row.acquisitionAudit ?? {status: 'not-audited'},
    signal,
    encoding: video
      .map(
        (v) =>
          `transfer=${v.color_transfer ?? 'unrecorded'}, matrix=${v.color_space ?? 'unrecorded'}, primaries=${v.color_primaries ?? 'unrecorded'}, range=${v.color_range ?? 'unrecorded'}`,
      )
      .join('; '),
    dolbyVision: dolby,
    derivativeHint,
    status:
      row.status === 'error' || row.status === 'source-changed'
        ? row.status
        : conflicting
          ? 'conflicting-evidence'
          : profile === 'unverified'
            ? 'needs-profile-review'
            : 'embedded-evidence',
    handling:
      (derivativeHint
        ? 'Possible export/proxy: verify whether color is already baked in before any transform. '
        : '') + handling(profile, dolby, streamHint, signal),
    transformApplied: false,
  };
}

const acquisitionFields = {
  pictureProfile: /(?:^|[.:])picture[ _-]?profile$/i,
  lens: /(?:^|\.)(?:LensType|LensModel|lens_model)$/i,
  focalLength: /(?:^|\.)(?:FocalLength|focal_length)$/i,
  aperture: /(?:^|\.)(?:FNumber|Aperture|f_number)$/i,
  shutter: /(?:^|\.)(?:ExposureTime|ShutterSpeed|exposure_time)$/i,
  iso: /(?:^|\.)(?:ISO|ISOSpeedRatings)$/i,
  exposureIndex: /(?:^|\.)(?:ExposureIndexAsa|ExposureIndex)$/i,
  whiteBalanceKelvin: /(?:^|\.)(?:WhiteBalanceKelvin)$/i,
  whiteBalanceTint: /(?:^|\.)(?:WhiteBalanceTintCc)$/i,
};

export function acquisitionEvidence(row) {
  return Object.fromEntries(
    Object.entries(acquisitionFields).map(([field, pattern]) => {
      const readings = Object.entries(row.tags ?? {})
        .filter(([key, value]) => pattern.test(key) && validReading(value))
        .map(([key, value]) => ({
          value: String(value).trim(),
          field: key,
          source: 'embedded metadata',
          scope: 'file-level declaration; not a per-frame measurement',
        }));
      const values = new Set(readings.map((reading) => reading.value));
      return [
        field,
        {
          status: values.size > 1 ? 'conflicting' : values.size ? 'recorded' : 'not-recorded',
          readings,
        },
      ];
    }),
  );
}

function validReading(value) {
  return (
    ['string', 'number'].includes(typeof value) &&
    !/^(?:\s*|n\/a|unknown|null)$/i.test(String(value).trim())
  );
}
