import {parseArgs} from './lib.mjs';
const args = parseArgs(process.argv.slice(2));
const message =
  'TikTok LIVE capture has moved to the VM. Run ClipCaptionAI-Cloud/scripts/tiktok-live-worker.mjs on the VM; local recording is disabled to protect streaming bandwidth. Never publishes directly.';
if (args.help || args.h) console.log(message);
else throw new Error(message);
