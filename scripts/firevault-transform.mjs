import path from 'node:path';
import os from 'node:os';
import {parseArgs, requireArg} from './lib.mjs';
import {registerTransform} from './lib-firevault-transforms.mjs';
const args = parseArgs(process.argv.slice(2));
if (args.help || args.h) {
  console.log(
    'Register a reviewed source-specific camera LUT (originals unchanged).\n--asset <id> --identity <current sha256 identity> --profile <sony-slog3|sony-slog2|sony-cine3|dji-dlog|dji-dlog-m|dji-dlog2> --gamut <s-gamut3.cine|s-gamut3|s-gamut|d-gamut|camera-native> --lut <file.cube> --notes <review evidence> --confirm-profile\nOptional --state-directory <FireVault state>. Get the exact current asset identity from /api/assets/:id; do not guess a gamma/gamut or reuse another source identity. Registration affects future local review derivatives only.',
  );
} else {
  const record = await registerTransform({
    stateDirectory: path.resolve(
      args['state-directory'] || path.join(os.homedir(), 'Library/Application Support/FireVault'),
    ),
    assetId: requireArg(args, 'asset'),
    identity: requireArg(args, 'identity'),
    profile: requireArg(args, 'profile'),
    gamut: requireArg(args, 'gamut'),
    notes: requireArg(args, 'notes'),
    lut: path.resolve(requireArg(args, 'lut')),
    confirmed: args['confirm-profile'] === true,
  });
  console.log(JSON.stringify(record));
}
