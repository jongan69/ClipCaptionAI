import path from 'node:path';
import {createWorkerStreamPolicy} from './lib-firevault-worker-stream-policy.mjs';
import {createWorkerQualification} from './lib-firevault-worker-qualification.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
import https from 'node:https';
import {readFile} from 'node:fs/promises';
import {createWorkerPilotStore} from './lib-firevault-worker-pilot.mjs';
import {createPilotHandler} from './lib-firevault-worker-pilot-http.mjs';
import {createWorkerSources} from './lib-firevault-worker-sources.mjs';
import {createWorkerMedia} from './lib-firevault-worker-media.mjs';
import {canonicalQualityVersion} from './lib-firevault-worker-contracts.mjs';
export async function createWorkerHost({configFile, catalog, quality, frameJobs, gate, busy}) {
  let config;
  try {
    config = JSON.parse(await readFile(configFile, 'utf8'));
  } catch (error) {
    if (error.code === 'ENOENT') return null;
    throw error;
  }
  if (!config.enabled) return null;
  const credential = JSON.parse(await readFile(config.credentialFile, 'utf8'));
  const store = createWorkerPilotStore(config.database);
  const sources = createWorkerSources({
    catalog,
    store,
    workerId: credential.workerId,
    busy,
    inspect: quality.inspect,
    transcriptVersion: config.transcriptVersion || null,
    transcribed: (a) =>
      frameJobs
        .list()
        .some(
          (j) =>
            j.assetId === a.id &&
            j.identity === reviewIdentity(a) &&
            j.status === 'ready' &&
            !j.range &&
            j.report?.transcript?.status === 'ready',
        ),
  });
  const streamPolicy = createWorkerStreamPolicy({
    file: path.join(path.dirname(configFile), 'worker-stream-policy.json'),
    fallback: gate,
  });
  const media = createWorkerMedia({gate: streamPolicy.gate});
  const server = https.createServer(
    {key: await readFile(config.key), cert: await readFile(config.cert), minVersion: 'TLSv1.2'},
    createPilotHandler({
      ...config,
      store,
      media,
      resolveSource: sources.resolve,
      qualification: createWorkerQualification({
        configFile: config.qualificationFile,
        media,
        store,
      }),
      canonicalReadback: async (spec) => {
        const asset = catalog.all().find((a) => a.id === spec.assetId);
        const record = asset && quality.inspect(asset);
        return record
          ? {
              identity: record.identity,
              workerReceipt: record.workerReceipt || null,
              status: record.status,
              report: record.report,
            }
          : null;
      },
      versions: [canonicalQualityVersion],
    }),
  );
  server.requestTimeout = 15000;
  server.headersTimeout = 10000;
  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(config.port, config.host, resolve);
  });
  let working = false,
    error = null;
  async function tick() {
    if (working) return;
    working = true;
    try {
      for (const item of store.projections()) {
        try {
          const result = JSON.parse(item.body);
          await sources.resolve(store.spec(item.job, item.worker));
          if (result.task === 'quality') await quality.acceptExternal(result, item.digest);
          else if (result.processingVersion === config.transcriptVersion)
            await frameJobs.acceptExternal(result, item.digest);
          else throw new Error('Processor projection not qualified');
          store.projected(item.job);
        } catch (failure) {
          store.projected(item.job, failure.message, failure.status === 409);
        }
      }
      await sources.tick();
      error = null;
    } catch (failure) {
      error = failure.message;
    } finally {
      working = false;
    }
  }
  const timer = setInterval(() => void tick(), 15000);
  timer.unref();
  return {
    tick,
    transferStatus: media.status,
    setStreamState: streamPolicy.update,
    delegated: (asset) =>
      store.delegated(asset.id, reviewIdentity(asset), 'quality', canonicalQualityVersion),
    address: () => server.address(),
    status: () => ({
      enabled: true,
      ...store.summary(),
      error,
      qualityVersion: canonicalQualityVersion,
      transcriptVersion: config.transcriptVersion || null,
      transferPolicy: 'Worker transfers use the current stream policy shown below',
    }),
    busy: sources.busy,
    close: () =>
      new Promise((resolve) => {
        clearInterval(timer);
        server.closeAllConnections();
        server.close(() => {
          store.close();
          resolve();
        });
      }),
  };
}
