import path from 'node:path';
import {parseArgs, requireArg, outputsRoot, loadEnv} from './lib.mjs';
import {collectResolvePackage, verifyResolvePackage} from './lib-firevault-resolve-release.mjs';
const usage =
  'Verify and collect a checksummed native Resolve handoff. --source DIRECTORY [--out NEW_DIRECTORY] [--dry-run]. Never modifies originals or grants grade approval.';
const args = parseArgs(process.argv.slice(2));
if (args.help || args.h) console.log(usage);
else {
  loadEnv();
  const source = path.resolve(requireArg(args, 'source', usage));
  if (args['dry-run']) {
    const verified = await verifyResolvePackage(source);
    console.log(
      JSON.stringify({
        verifiedFiles: Object.keys(verified.files).length,
        manifest: verified.manifest,
      }),
    );
  } else {
    const destination = path.resolve(
      args.out || path.join(outputsRoot, 'resolve-release-' + Date.now()),
    );
    const receipt = await collectResolvePackage({source, destination});
    console.log(JSON.stringify({destination, ...receipt}));
  }
}
