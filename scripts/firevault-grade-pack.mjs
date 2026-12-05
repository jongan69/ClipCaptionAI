import path from 'node:path';
import {readFile, writeFile, mkdir, appendFile} from 'node:fs/promises';
import {parseArgs, requireArg, outputsRoot} from './lib.mjs';
import {gradeRecipe} from './lib-firevault-grade-recipes.mjs';
import {creativeCube, creativeLooks} from './lib-firevault-creative-luts.mjs';
import {validateCube} from './lib-firevault-transforms.mjs';
const args = parseArgs(process.argv.slice(2));
const usage =
  'Build revision-bound grading candidates for every catalog entry. --catalog FILE --evidence FILE --quality FILE [--out NEW_DIRECTORY]. Produces portable JSON recipes and creative cubes, not native Resolve PowerGrades. Never applies grades or changes originals.';
if (args.help || args.h) console.log(usage);
else {
  const read = async (key) => JSON.parse(await readFile(requireArg(args, key, usage), 'utf8'));
  const catalog = await read('catalog'),
    evidence = await read('evidence'),
    quality = await read('quality');
  if (!Array.isArray(catalog.items) || !evidence.assets || !quality.assets || !quality.reviews)
    throw new Error('Invalid grade-pack inputs');
  const out = path.resolve(args.out || path.join(outputsRoot, 'grade-pack-' + Date.now()));
  await mkdir(out, {recursive: false});
  await mkdir(path.join(out, 'LUTs'));
  const looks = [];
  for (const name of Object.keys(creativeLooks)) {
    const bytes = Buffer.from(creativeCube(name)),
      file = `LUTs/${name}-rec709-v1.cube`;
    await writeFile(path.join(out, file), bytes, {flag: 'wx'});
    looks.push({name, file, ...validateCube(bytes), input: 'normalized SDR Rec.709 only'});
  }
  const summary = {
    version: 1,
    createdAt: new Date().toISOString(),
    total: 0,
    statuses: {},
    holdReasons: {},
    looks,
    nativePowerGradesExported: 0,
    approvedGrades: 0,
    sourceFreshness:
      'Snapshot identities only; resolve and revalidate file identity before applying',
    originalsModified: false,
  };
  for (const asset of catalog.items) {
    const recipe = gradeRecipe(
      asset,
      evidence.assets[asset.id],
      quality.assets[asset.id],
      quality.reviews[asset.id],
      looks,
    );
    await appendFile(path.join(out, 'recipes.jsonl'), JSON.stringify(recipe) + '\n', {mode: 0o600});
    summary.total++;
    summary.statuses[recipe.status] = (summary.statuses[recipe.status] || 0) + 1;
    for (const reason of recipe.holds)
      summary.holdReasons[reason] = (summary.holdReasons[reason] || 0) + 1;
  }
  await writeFile(path.join(out, 'manifest.json'), JSON.stringify(summary, null, 2) + '\n');
  await writeFile(
    path.join(out, 'README.txt'),
    'Portable grading candidates, not completed PowerGrades. Each recipe is bound to a catalog source revision. Validate current source before use. Apply input normalization, then exposure/white balance, then ONE selected creative look, then validate SDR delivery. Held recipes must not render automatically. Creative cubes are shared intentionally; duplicated LUTs do not provide camera calibration. Native DRX exports and visual approval remain outstanding. Originals are never modified.\n',
  );
  console.log(JSON.stringify({out, ...summary}));
}
