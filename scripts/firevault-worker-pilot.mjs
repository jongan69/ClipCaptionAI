import https from 'node:https';
import path from 'node:path';
import {readFile} from 'node:fs/promises';
import {parseArgs, requireArg, loadEnv} from './lib.mjs';
import {createWorkerPilotStore} from './lib-firevault-worker-pilot.mjs';
import {createPilotHandler} from './lib-firevault-worker-pilot-http.mjs';
const args = parseArgs(process.argv.slice(2));
const usage =
  'Cached-media Windows quality pilot over TLS. --config FILE. Experimental evidence only; media transfers and transcription disabled. Run with Bun.';
if (args.help || args.h) console.log(usage);
else {
  loadEnv();
  const config = JSON.parse(
    await readFile(path.resolve(requireArg(args, 'config', usage)), 'utf8'),
  );
  const store = createWorkerPilotStore(config.database);
  const server = https.createServer(
    {key: await readFile(config.key), cert: await readFile(config.cert), minVersion: 'TLSv1.2'},
    createPilotHandler({...config, store}),
  );
  server.requestTimeout = 15000;
  server.headersTimeout = 10000;
  server.listen(config.port, config.host, () =>
    console.log(
      `Experimental worker pilot listening on ${config.host}:${config.port}; bulk transfers disabled`,
    ),
  );
  for (const signal of ['SIGTERM', 'SIGINT'])
    process.on(signal, () =>
      server.close(() => {
        store.close();
        process.exit(0);
      }),
    );
}
