import {readDeployment} from './lib-firevault-deployment.mjs';
import {createWorkerHost} from './lib-firevault-worker-host.mjs';
import {createSourceContext} from './lib-firevault-context.mjs';
import {createPurposes} from './lib-firevault-purposes.mjs';
import {createStories} from './lib-firevault-stories.mjs';
import {createTranscriptAnalysis} from './lib-firevault-transcript-analysis.mjs';
import {createQuality} from './lib-firevault-quality.mjs';
import {createFinishing} from './lib-firevault-finishing.mjs';
import {createIngestion} from './lib-firevault-ingestion.mjs';
import {createIndexer} from './lib-firevault-indexer.mjs';
import {createVisualIndexer} from './lib-firevault-visual-indexer.mjs';
import {createMoments} from './lib-firevault-moments.mjs';
import {createFrameJobs} from './lib-firevault-frame-jobs.mjs';
import {createFilesLibrary, localNetworkNames} from './lib-firevault-files.mjs';
import path from 'node:path';
import os from 'node:os';
import {fileURLToPath} from 'node:url';
import {mkdir, readFile} from 'node:fs/promises';
import {parseArgs, outputsRoot} from './lib.mjs';
import {createCatalog} from './lib-firevault-catalog.mjs';
import {createGenerations, probe, simplePlan} from './lib-firevault-media.mjs';
import {createFireVaultServer} from './lib-firevault-http.mjs';
import {createCloudLibrary} from './lib-firevault-cloud.mjs';
import {createSources, mountedMediaVolumes} from './lib-firevault-sources.mjs';
import {createCameraImporter} from './lib-firevault-import.mjs';
import {createPreviews} from './lib-firevault-preview.mjs';
import {createDestinationStatus} from './lib-firevault-destinations.mjs';
import {createLearningStatus} from './lib-firevault-learning.mjs';
import {createReviews} from './lib-firevault-review.mjs';
import {createResumableUploads} from './lib-firevault-resume.mjs';
import {createUploads} from './lib-firevault-upload.mjs';
import {createCloudImport} from './lib-firevault-cloud-import.mjs';
import {createTransferGate} from './lib-firevault-transfer-gate.mjs';
import {createProductionBridge} from './lib-firevault-production.mjs';

const args = parseArgs(process.argv.slice(2));
if (args.help || args.h) {
  console.log(
    'FireVault — shared LAN footage and prompt edits\nUsage: bun scripts/firevault.mjs --root <mounted-drive> --host <LAN-IP> [--port 8788] [--state DIRECTORY] [--config FILE]\nSet CCA_OUTPUTS_ROOT to an existing directory on the archive drive.',
  );
  process.exit(0);
}
if (!args.root || !args.host) throw new Error('--root and --host are required.');
const root = path.resolve(args.root),
  host = String(args.host),
  port = Number(args.port ?? 8788);
if (!Number.isInteger(port) || port < 1024 || port > 65535) throw new Error('Invalid port.');
const localAddresses = Object.values(os.networkInterfaces())
  .flat()
  .filter(Boolean)
  .map((item) => item.address);
if (!localAddresses.includes(host)) throw new Error('Choose an address assigned to this Mac.');
if (!path.resolve(outputsRoot).startsWith(root + path.sep))
  throw new Error('CCA_OUTPUTS_ROOT must be inside the mounted archive.');
const stateDirectory = path.resolve(
  args.state ??
    process.env.FIREVAULT_STATE_DIRECTORY ??
    path.join(os.homedir(), 'Library', 'Application Support', 'FireVault'),
);
const deployment = await readDeployment(
  path.resolve(args.config ?? path.join(stateDirectory, 'deployment.json')),
);
const folders = deployment.folders;
const discover = () => mountedMediaVolumes(deployment);
await mkdir(stateDirectory, {recursive: true});
const primary = await createCatalog(root, folders, {
  snapshot: path.join(stateDirectory, 'catalog.json'),
});
const catalog = await createSources({
  primary,
  primaryRoot: root,
  primaryFolders: folders,
  stateDirectory,
  factory: createCatalog,
  discover,
  excludedRoots: deployment.excludedRoots,
  macRoots: [
    {root: path.join(os.homedir(), 'Movies'), label: 'Mac Movies', uuid: 'mac-movies'},
    {
      root: fileURLToPath(new URL('../outputs/', import.meta.url)),
      label: 'Mac app outputs',
      uuid: 'mac-app-outputs',
    },
  ],
});
let visualIndexer, quality, transcriptAnalysis, stories, purposes, sourceContext, workerHost;
const generations = await createGenerations({
  directory: path.join(outputsRoot, 'firevault'),
  catalog,
  blocked: () =>
    purposes?.busy() ||
    stories?.busy() ||
    visualIndexer?.busy() ||
    quality?.busy() ||
    transcriptAnalysis?.busy(),
  finishing: createFinishing({stateDirectory}),
});
const beforeTransfer = createTransferGate(path.join(stateDirectory, 'network-quiet.json'));
const cloud = await createCloudLibrary({
  origin: deployment.vmOrigin,
  snapshot: path.join(stateDirectory, 'cloud.json'),
  importer: createCloudImport({
    origin: deployment.vmOrigin,
    directory: path.join(outputsRoot, 'Uploads'),
    online: () => catalog.online(),
    beforeTransfer,
  }),
  beforeTransfer,
});
const previews = await createPreviews({
  directory: path.join(outputsRoot, 'previews'),
  catalog,
  busy: () =>
    generations.list().some((row) => row.status === 'rendering') ||
    visualIndexer?.busy() ||
    quality?.busy() ||
    transcriptAnalysis?.busy(),
});
const uploads = await createUploads({
  root,
  directory: path.join(outputsRoot, 'Uploads'),
  catalog,
  probe,
});
const camera = await createCameraImporter({
  root,
  directory: path.join(outputsRoot, 'Imports'),
  catalog,
  discover,
});
const reviews = await createReviews({file: path.join(stateDirectory, 'reviews.json')});
const production = await createProductionBridge({
  expectedPostAccount: deployment.expectedPostAccount,
  selectedAssetIds: deployment.vmSourceAssetIds,
  origin: deployment.vmOrigin,
  beforeTransfer,
  catalog,
  root,
  stateFile: path.join(stateDirectory, 'production-bridge.json'),
});
const libraryPolicy = JSON.parse(
  await readFile(path.join(stateDirectory, 'library-policy.json'), 'utf8').catch((error) => {
    if (error.code === 'ENOENT') return 'null';
    throw error;
  }),
);
const filesLibrary = await createFilesLibrary({
  webPort: port,
  root,
  stateDirectory,
  catalog,
  generations,
  reviews,
  libraryPolicy,
});
const mediaBusy = () =>
  purposes?.busy() ||
  stories?.busy() ||
  generations.list().some((row) => row.status === 'rendering');
let wakeIndexAfterTranscript;
const frameJobs = await createFrameJobs({
  directory: path.join(outputsRoot, 'Frames'),
  catalog,
  busy: () => mediaBusy() || visualIndexer?.busy() || quality?.busy() || transcriptAnalysis?.busy(),
  onReady: (event) => wakeIndexAfterTranscript?.(event),
});
const moments = createMoments({
  searchAliases: libraryPolicy?.searchAliases,
  stateDirectory,
  catalog,
  probe,
  frameJobs,
  transcriptAnalysis: (...args) => transcriptAnalysis?.lookup(...args),
  sourceContext: (asset) => sourceContext?.context(asset),
});
sourceContext = await createSourceContext({
  stateDirectory,
  catalog,
  moments,
  libraryPolicy,
  frameJobs,
});
transcriptAnalysis = await createTranscriptAnalysis({
  stateDirectory,
  catalog,
  frameJobs,
  busy: () =>
    mediaBusy() ||
    previews.busy() ||
    visualIndexer?.busy() ||
    quality?.busy() ||
    frameJobs.list().some((j) => ['queued', 'running'].includes(j.status)),
});
visualIndexer = await createVisualIndexer({
  stateDirectory,
  catalog,
  frameJobs,
  moments,
  libraryPolicy,
  busy: () => mediaBusy() || previews.busy() || quality?.busy() || transcriptAnalysis?.busy(),
});
const indexer = await createIndexer({
  stateDirectory,
  catalog,
  frameJobs,
  probe,
  libraryPolicy,
  busy: () => mediaBusy() || visualIndexer.busy() || quality?.busy() || transcriptAnalysis?.busy(),
});
quality = await createQuality({
  delegated: (asset) => workerHost?.delegated(asset) || false,
  stateDirectory,
  directory: path.join(outputsRoot, 'QualityPreviews'),
  catalog,
  busy: () =>
    mediaBusy() ||
    previews.busy() ||
    visualIndexer.busy() ||
    transcriptAnalysis?.busy() ||
    frameJobs.list().some((job) => ['queued', 'running'].includes(job.status)),
});
purposes = await createPurposes({
  stateDirectory,
  moments,
  catalog,
  reviews,
  libraryPolicy,
  quality: (asset) => quality.inspect(asset),
  busy: () =>
    stories?.busy() ||
    generations.list().some((r) => r.status === 'rendering') ||
    previews.busy() ||
    visualIndexer.busy() ||
    quality.busy() ||
    transcriptAnalysis.busy() ||
    frameJobs.list().some((j) => ['queued', 'running'].includes(j.status)),
});
stories = await createStories({
  sourceContext: (asset) => sourceContext.context(asset),
  purposes,
  libraryPolicy,
  stateDirectory,
  directory: path.join(outputsRoot, 'firevault'),
  catalog,
  reviews,
  moments,
  generations,
  blocked: () =>
    purposes.busy() ||
    generations.list().some((r) => r.status === 'rendering') ||
    visualIndexer.busy() ||
    quality.busy() ||
    transcriptAnalysis.busy() ||
    frameJobs.list().some((j) => ['queued', 'running'].includes(j.status)),
});
const ingestion = createIngestion({stateDirectory, catalog, frameJobs});
workerHost = await createWorkerHost({
  configFile: path.join(stateDirectory, 'worker-host.json'),
  catalog,
  quality,
  frameJobs,
  gate: beforeTransfer,
  busy: () => mediaBusy() || quality.busy() || visualIndexer.busy(),
});
const server = createFireVaultServer({
  workerHost,
  imagesRoot: path.join(root, 'FireVault', 'Images'),
  imagesPassword: process.env.FIREVAULT_IMAGES_PASSWORD,
  gradeIntakeDirectory: path.join(root, 'FireVault', 'Grade Intake'),
  gradingDirectory: path.join(root, 'FireVault', 'Review Library', '05 Grading Tools'),
  sourceContext,
  stories,
  purposes,
  quality,
  ingestion,
  indexer: {
    read: () => ({
      ...indexer.read(),
      visual: visualIndexer.read(),
      speechAnalysis: transcriptAnalysis.read(),
      editingPurposes: purposes.status(),
    }),
  },
  moments,
  frameJobs,
  filesLibrary,
  libraryPolicy,
  production,
  reviews,
  learning: createLearningStatus({origin: deployment.vmOrigin}),
  resumable: createResumableUploads({
    directory: path.join(outputsRoot, 'Uploads'),
    catalog,
    uploads,
  }),
  destinations: createDestinationStatus({origin: deployment.vmOrigin}),
  catalog,
  generations,
  probe,
  plan: simplePlan,
  uiRoot: fileURLToPath(new URL('../assets/firevault/', import.meta.url)),
  hosts: new Set([
    `${host}:${port}`,
    ...(await localNetworkNames(deployment.localAliases)).map((name) => `${name}:${port}`),
  ]),
  cloud,
  previews,
  uploads,
  camera,
});
// Allow large LAN uploads on slower Wi-Fi; bodies remain streamed and size bounded.
server.requestTimeout = 4 * 60 * 60 * 1000;
server.listen(port, host, () => console.log(`FireVault listening at http://${host}:${port}`));
void primary.scan();
void cloud.refresh().then(() => cloud.archiveReady(uploads));
void production.tick();
void catalog.refresh();
void camera.refresh();
setInterval(() => void camera.refresh(), 15000).unref();
setInterval(() => void cloud.refresh(), 60000).unref();
setInterval(() => void catalog.refresh(), 15000).unref();
setInterval(() => void production.tick(), 60000).unref();
setInterval(() => void cloud.archiveReady(uploads), 60000).unref();

void filesLibrary.tick();
setInterval(() => void filesLibrary.tick(), 15000).unref();

setInterval(() => void frameJobs.tick(), 15000).unref();

if (process.env.FIREVAULT_INDEX_ON_TRANSCRIPT_READY === '1') {
  let pending = false;
  wakeIndexAfterTranscript = (event) => {
    if (!event.transcriptReady || pending) return;
    pending = true;
    setTimeout(() => {
      void Promise.resolve()
        .then(() => indexer.tick())
        .catch((error) => console.error('Index completion follow-up failed:', error.message))
        .finally(() => { pending = false; });
    }, 1000).unref();
  };
}
setInterval(() => void indexer.tick(), 60000).unref();
setInterval(() => void visualIndexer.tick(), 60000).unref();

setInterval(() => void quality.tick(), 15000).unref();

setInterval(() => void transcriptAnalysis.tick(), 47000).unref();

setInterval(
  () =>
    void stories
      .tick()
      .catch((error) => console.error('Story persistence failure:', error.message)),
  2000,
).unref();

void purposes.tick();
setInterval(() => void purposes.tick(), 53000).unref();
