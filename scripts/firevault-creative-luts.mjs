import path from 'node:path';
import {writeFile, mkdir, readFile} from 'node:fs/promises';
import {parseArgs, outputsRoot} from './lib.mjs';
import {creativeCube, creativeLooks} from './lib-firevault-creative-luts.mjs';
import {validateCube} from './lib-firevault-transforms.mjs';
const args = parseArgs(process.argv.slice(2));
if (args.help || args.h) {
  console.log(
    'Generate review-only SDR creative LUTs. --out <new directory> [--evidence <source-evidence.json>]\nOriginal footage is untouched. Camera log/HDR must be normalized separately.',
  );
} else {
  const directory = path.resolve(
    args.out || path.join(outputsRoot, 'creative-luts', String(Date.now())),
  );
  await mkdir(directory, {recursive: false});
  const manifest = {
    version: 1,
    createdAt: new Date().toISOString(),
    status: 'creative-review-required',
    input: 'normalized display-referred SDR Rec.709 RGB, full normalized cube domain',
    output: 'SDR Rec.709',
    automaticApplication: false,
    looks: [],
    evidenceGroups: [],
  };
  for (const name of Object.keys(creativeLooks)) {
    const bytes = Buffer.from(creativeCube(name));
    const file = name + '-rec709-v1.cube';
    await writeFile(path.join(directory, file), bytes, {flag: 'wx'});
    manifest.looks.push({name, file, ...validateCube(bytes)});
  }
  if (args.evidence) {
    const evidence = JSON.parse(await readFile(path.resolve(args.evidence), 'utf8'));
    const groups = new Map();
    for (const value of Object.values(evidence.assets)) {
      const group = {
        camera: value.source || 'unidentified',
        model: value.model || 'unidentified',
        profile: value.profile || 'unidentified',
        status: value.status || 'unidentified',
        dolbyVision: Boolean(value.dolbyVision),
      };
      const key = JSON.stringify(group);
      const existing = groups.get(key) || {...group, count: 0};
      existing.count++;
      groups.set(key, existing);
    }
    manifest.evidenceGroups = [...groups.values()].sort((a, b) => b.count - a.count);
    manifest.auditScope =
      'Existing evidence inventory; includes archived records. No fresh source freshness or visual validation implied.';
  }
  await writeFile(path.join(directory, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');
  await writeFile(
    path.join(directory, 'README.txt'),
    [
      'FireVault creative LUT candidates v1',
      'Natural daylight: gentle contrast, restrained saturation, neutral gray axis.',
      'Punchy nightlife: stronger contrast and saturation with gamut headroom protection.',
      'Both are creative looks, NOT camera calibration or log-to-Rec709 transforms.',
      'Order: verify camera/gamma/gamut/range -> technical normalization -> white balance/exposure -> creative LUT -> shot review.',
      'Sony S-Log/Cine, DJI D-Log variants, iPhone HDR and HLG/PQ require their verified technical normalization first.',
      'Unknown or conflicting profiles: do not apply automatically. Camera brand and BT709 tags alone do not establish recording profile.',
      'Do not register these files as camera transforms. Keep originals unchanged.',
      'Review skin, LEDs, skies, highlights and shot continuity. LUTs cannot fix white balance, noise, clipped highlights or mixed lighting.',
      'Manifest counts describe saved evidence, not a claim every source was re-inspected.',
    ].join('\n') + '\n',
  );
  console.log(
    JSON.stringify({
      directory,
      looks: manifest.looks,
      evidenceGroups: manifest.evidenceGroups.length,
    }),
  );
}
