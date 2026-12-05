import path from 'node:path';
import {readFile, mkdir, appendFile, writeFile, realpath, stat} from 'node:fs/promises';
import {parseArgs, requireArg, outputsRoot} from './lib.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
const args = parseArgs(process.argv.slice(2));
const usage =
  'Audit every catalog entry for LUT readiness without altering media. --catalog FILE --evidence FILE --quality FILE [--out NEW_DIRECTORY]';
if (args.help || args.h) {
  console.log(usage);
} else {
  const catalog = JSON.parse(await readFile(requireArg(args, 'catalog', usage), 'utf8'));
  const evidence = JSON.parse(await readFile(requireArg(args, 'evidence', usage), 'utf8'));
  const quality = JSON.parse(await readFile(requireArg(args, 'quality', usage), 'utf8'));
  if (!Array.isArray(catalog.items) || !evidence.assets || !quality.assets)
    throw new Error('Invalid audit inputs');
  const root = await realpath(catalog.root);
  const out = path.resolve(args.out || path.join(outputsRoot, 'lut-audit-' + Date.now()));
  await mkdir(out, {recursive: false});
  const summary = {
    version: 1,
    startedAt: new Date().toISOString(),
    total: catalog.items.length,
    checked: 0,
    availability: {},
    readiness: {},
    visualScreening: {},
    groups: {},
    originalsModified: false,
    limitation:
      'Metadata freshness and existing three-frame screening only. Not full visual inspection or LUT approval.',
  };
  for (const asset of catalog.items) {
    const identity = reviewIdentity(asset),
      source = evidence.assets[asset.id],
      screen = quality.assets[asset.id];
    let availability = 'current',
      error = null;
    try {
      const file = await realpath(path.resolve(root, asset.relative));
      if (!file.startsWith(root + path.sep)) throw new Error('Source escapes catalog root');
      const info = await stat(file);
      if (
        !info.isFile() ||
        info.size !== asset.bytes ||
        Math.abs(info.mtimeMs - asset.modified) > 1
      )
        availability = 'changed';
    } catch (e) {
      availability = e.code === 'ENOENT' ? 'offline' : 'error';
      error = e.message;
    }
    const fresh =
      availability === 'current' &&
      source?.identity === identity &&
      source.status === 'embedded-evidence';
    let readiness = 'needs-profile-review';
    if (availability !== 'current') readiness = 'source-unavailable-or-changed';
    else if (!source || source.identity !== identity) readiness = 'needs-metadata-audit';
    else if (source.dolbyVision) readiness = 'dolby-vision-review';
    else if (fresh && source.profile === 'rec709') readiness = 'sdr-creative-look-candidate';
    else if (fresh && ['hlg', 'pq'].includes(source.profile))
      readiness = 'hdr-normalization-required';
    else if (fresh && /log|cine/.test(source.profile))
      readiness = 'verified-input-transform-required';
    const visual = screen?.identity === identity ? screen.status : 'pending';
    const row = {
      assetId: asset.id,
      name: asset.name,
      relative: asset.relative,
      identity,
      availability,
      error,
      camera: source?.source || 'unidentified',
      profile: source?.profile || 'unverified',
      evidenceFresh: fresh,
      acquisition: source?.acquisition || null,
      readiness,
      visualScreening: visual,
      samples: screen?.identity === identity ? screen.report?.samples || [] : [],
      flags: screen?.identity === identity ? screen.report?.flags || [] : [],
      screeningError: screen?.identity === identity ? screen.error || null : null,
      approvedForAutomaticLut: false,
    };
    await appendFile(path.join(out, 'clips.jsonl'), JSON.stringify(row) + '\n', {mode: 0o600});
    for (const [field, key] of [
      ['availability', availability],
      ['readiness', readiness],
      ['visualScreening', visual],
      ['groups', row.camera + ' | ' + row.profile],
    ])
      summary[field][key] = (summary[field][key] || 0) + 1;
    summary.checked++;
    if (summary.checked % 1000 === 0)
      console.log(JSON.stringify({checked: summary.checked, total: summary.total}));
  }
  summary.completedAt = new Date().toISOString();
  await writeFile(path.join(out, 'summary.json'), JSON.stringify(summary, null, 2) + '\n');
  console.log(JSON.stringify({out, ...summary}));
}
