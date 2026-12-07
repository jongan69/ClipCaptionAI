import {createHash, randomUUID} from 'node:crypto';
import {createReadStream, createWriteStream} from 'node:fs';
import {
  lstat,
  stat,
  statfs,
  realpath,
  readdir,
  readFile,
  writeFile,
  mkdir,
  rm,
  rename,
  rmdir,
} from 'node:fs/promises';
import {pipeline} from 'node:stream/promises';
import {parseArgs} from 'node:util';
import path from 'node:path';

const help =
  'Usage: bun scripts/firevault-sony-intake.mjs --inbox ABSOLUTE_DIR --imports ABSOLUTE_DIR [--source sony|apple-photos|apple-photos-picker|google-photos-export|icloud-drive] [(--file NAME | --next) --status FIREVAULT_ORIGIN --apply]\nWithout --apply, list candidates without reading or writing media.';
const {values: args} = parseArgs({
  options: {
    inbox: {type: 'string'},
    source: {type: 'string', default: 'sony'},
    imports: {type: 'string'},
    file: {type: 'string'},
    apply: {type: 'boolean'},
    next: {type: 'boolean'},
    'expect-sha256': {type: 'string'},
    status: {type: 'string'},
    help: {type: 'boolean', short: 'h'},
  },
});
if (args.help) {
  console.log(help);
  process.exit(0);
}
const providers = {
  sony: {
    folder: 'Sony Cloud',
    source: 'sony-creators-cloud/drive-folder',
    images: false,
  },
  'apple-photos': {folder: 'Photo Exports', source: 'apple-photos/export', images: true},
  'icloud-drive': {
    folder: 'Team Drops',
    source: 'icloud-drive/shared-folder',
    images: true,
    sharedDrop: true,
  },
  'apple-photos-picker': {
    folder: 'Photo Exports',
    source: 'apple-photos/selected-representation',
    images: true,
  },
  'google-photos-export': {
    folder: 'Photo Exports',
    source: 'google-photos/selected-export',
    images: true,
  },
};
if (!Object.hasOwn(providers, args.source)) throw new Error('Unknown intake source.');
const provider = providers[args.source];
const video = /\.(mp4|mov|m4v)$/i;
const image = /\.(heic|heif|jpe?g|png)$/i;
const selectedMedia = (name) => video.test(name) || (provider.images && image.test(name));
const stableFor = 120_000;
const reserve = 10 * 1024 ** 3;
const maxVideoBytes = 25 * 1000 ** 3;
const safeName = (name) => {
  if (
    !name ||
    name.startsWith('.') ||
    /[\/\\\x00-\x1f\x7f]/u.test(name) ||
    Buffer.byteLength(name) > 200
  )
    throw new Error('Unsafe intake filename');
  return name;
};
const digest = async (file) => {
  const h = createHash('sha256');
  for await (const bytes of createReadStream(file)) h.update(bytes);
  return h.digest('hex');
};
const nullable = (err) => {
  if (err.code !== 'ENOENT') throw err;
  return null;
};
const sig = (s) => [s.dev, s.ino, s.size, s.mtimeMs, s.ctimeMs].join('/');
const overlaps = (a, b) => a === b || a.startsWith(b + path.sep) || b.startsWith(a + path.sep);
async function directory(input) {
  if (!input || !path.isAbsolute(input)) throw new Error(help);
  const abs = await realpath(input);
  const info = await stat(abs);
  if (!info.isDirectory() || abs !== input)
    throw new Error('Use an existing, canonical directory.');
  return {abs, key: [info.dev, info.ino].join('/')};
}
async function unchanged(dir) {
  if ((await directory(dir.abs)).key !== dir.key)
    throw new Error('Intake or archive mount changed.');
}
async function member(dir, name, max = Infinity) {
  const file = path.join(dir, safeName(name));
  const st = await lstat(file);
  if (!st.isFile() || st.size < 1 || st.size > max || (await realpath(file)) !== file)
    throw new Error('Intake requires a regular file within the requested size.');
  return {file, st};
}
async function sourceStable(source) {
  if (sig(await lstat(source.file)) !== sig(source.st))
    throw new Error('Source changed; retry after sync.');
}
async function copyVerified(source, dest, hash) {
  await pipeline(
    createReadStream(source.file),
    createWriteStream(dest, {flags: 'wx', mode: 0o600}),
  );
  await sourceStable(source);
  if ((await stat(dest)).size !== source.st.size || (await digest(dest)) !== hash)
    throw new Error('Staged bytes failed verification.');
}
async function existingCameraCopy(imports, hash, bytes) {
  const raw = await readFile(path.join(imports.abs, 'imports.json'), 'utf8').catch(nullable);
  if (raw === null) return null;
  const entries = Object.values(JSON.parse(raw));
  for (const row of entries) {
    if (row.sha256 !== hash || row.bytes !== bytes) continue;
    const copy = await member(imports.abs, row.filename).catch(nullable);
    if (copy?.st.size === bytes && (await digest(copy.file)) === hash) {
      await sourceStable(copy);
      return path.basename(copy.file);
    }
  }
  return null;
}
async function idle() {
  if (!args.status) throw new Error('Apply requires the archive host FireVault origin.');
  const origin = new URL(args.status);
  if (
    !['http:', 'https:'].includes(origin.protocol) ||
    origin.username ||
    origin.password ||
    origin.pathname !== '/' ||
    origin.search ||
    origin.hash
  )
    throw new Error('Supply only the FireVault HTTP(S) origin.');
  const response = await fetch(new URL('/api/status', origin), {
    redirect: 'error',
    signal: AbortSignal.timeout(4000),
  });
  if (!response.ok) throw new Error('FireVault status unavailable; intake held.');
  const {camera, production, transfers} = await response.json();
  const idleStates = ['idle', 'ready', 'waiting', 'complete', 'completed', 'done'];
  const productionIdle =
    idleStates.includes(production?.phase) ||
    (production?.phase === 'paused' && production?.pending === 0 && production?.file == null);
  if (
    !idleStates.includes(camera?.phase) ||
    camera?.file != null ||
    !productionIdle ||
    !Array.isArray(transfers) ||
    transfers.length
  )
    throw new Error('FireVault is busy or its state is unknown; intake held.');
}
async function nextFile(root, imports, inbox, names, candidate) {
  const videos = names.filter((n) => selectedMedia(n));
  if (!provider.sharedDrop && videos.length > 100)
    throw new Error('Pilot intake is limited to 100 visible media files.');
  const stamps = new Set();
  if (await lstat(root).catch(nullable)) {
    await directory(root);
    const children = await readdir(root, {withFileTypes: true});
    for (const d of children) {
      if (!d.isDirectory() || !/^[a-f0-9]{64}$/.test(d.name)) continue;
      const dest = path.join(root, d.name);
      const receipt = await member(dest, 'intake-receipt.json', 64 * 1024).catch(nullable);
      if (!receipt) continue;
      const row = JSON.parse(await readFile(receipt.file, 'utf8'));
      if (row.sha256 !== d.name) throw new Error('Invalid Sony import receipt.');
      const asset = await member(
        row.archiveCameraCopy ? imports.abs : dest,
        row.archiveCameraCopy ?? row.sourceName,
      ).catch(nullable);
      if (asset?.st.size !== row.bytes || sig(asset.st) !== row.archiveFingerprint) continue;
      if (row.sidecar) {
        const xml = await member(dest, row.sidecar.name, 8 * 1024 ** 2).catch(nullable);
        if (!xml || sig(xml.st) !== row.archiveSidecarFingerprint) continue;
      }
      stamps.add(
        JSON.stringify([
          row.source,
          row.sourceName,
          row.sourceFingerprint,
          row.sidecar?.fingerprint ?? null,
        ]),
      );
      for (const observed of row.observedSources ?? [])
        stamps.add(JSON.stringify(observed.length === 3 ? [row.source, ...observed] : observed));
    }
  }
  for (const name of videos) {
    const {sidecars} = candidate(name);
    if (sidecars.length > 1) {
      if (provider.sharedDrop) continue;
      throw new Error('Ambiguous sidecar association; use a named import.');
    }
    if (
      provider.sharedDrop &&
      names.some(
        (n) =>
          n !== name &&
          selectedMedia(n) &&
          path.parse(n).name.toLowerCase() === path.parse(name).name.toLowerCase(),
      )
    )
      continue;
    const s = await member(inbox.abs, name, maxVideoBytes);
    const xml = sidecars.length ? await member(inbox.abs, sidecars[0], 8 * 1024 ** 2) : null;
    if (
      [s, xml]
        .filter(Boolean)
        .some((x) => Date.now() - Math.max(x.st.mtimeMs, x.st.ctimeMs) < stableFor)
    )
      continue;
    if (!stamps.has(JSON.stringify([provider.source, name, sig(s.st), xml ? sig(xml.st) : null])))
      return name;
  }
  return null;
}
async function run() {
  const inbox = await directory(args.inbox);
  const imports = await directory(args.imports);
  if (overlaps(inbox.abs, imports.abs)) throw new Error('Intake and archive must not overlap.');
  const files = await readdir(inbox.abs, {withFileTypes: true});
  const names = files
    .filter((f) => f.isFile() && !f.name.startsWith('.'))
    .map((f) => f.name)
    .sort();
  const candidate = (name) => {
    const stem = path.parse(name).name.toLowerCase();
    const sidecars = names.filter((n) => {
      const p = path.parse(n);
      if (provider.images)
        return (
          (p.ext.toLowerCase() === '.xmp' ||
            (provider.sharedDrop && p.ext.toLowerCase() === '.json')) &&
          p.name.toLowerCase() === stem
        );
      return p.ext.toLowerCase() === '.xml' && [stem, stem + 'm01'].includes(p.name.toLowerCase());
    });
    return {name, sidecars};
  };
  if (!args.apply) {
    console.log(JSON.stringify(names.filter((n) => selectedMedia(n)).map(candidate)));
    return;
  }
  if (Boolean(args.file) === Boolean(args.next))
    throw new Error('Select exactly one file or --next.');
  if (args['expect-sha256'] && (args.next || !/^[a-f0-9]{64}$/.test(args['expect-sha256'])))
    throw new Error('Expected SHA-256 requires one named file and a lowercase hex digest.');
  await idle();
  const root = path.join(imports.abs, provider.folder);
  const name = args.next
    ? await nextFile(root, imports, inbox, names, candidate)
    : safeName(args.file);
  if (!name) {
    console.log(JSON.stringify({outcome: 'no-ready-files'}));
    return;
  }
  if (!selectedMedia(name) || !names.includes(name))
    throw new Error('Select one supported media file from the plan.');
  if (
    provider.images &&
    names.some(
      (n) =>
        n !== name &&
        selectedMedia(n) &&
        path.parse(n).name.toLowerCase() === path.parse(name).name.toLowerCase(),
    )
  )
    throw new Error('Matching companion media needs paired review; neither file was imported.');
  const {sidecars} = candidate(name);
  if (
    sidecars.length > 1 ||
    (sidecars.length &&
      names.some(
        (n) => n !== name && selectedMedia(n) && candidate(n).sidecars.includes(sidecars[0]),
      ))
  )
    throw new Error('Ambiguous sidecar association; leave originals untouched.');
  const source = await member(inbox.abs, name, maxVideoBytes);
  const sidecar = sidecars.length ? await member(inbox.abs, sidecars[0], 8 * 1024 ** 2) : null;
  if (
    [source, sidecar]
      .filter(Boolean)
      .some((s) => Date.now() - Math.max(s.st.mtimeMs, s.st.ctimeMs) < stableFor)
  )
    throw new Error('File recently changed; leave it time to finish syncing.');
  const lock = path.join(imports.abs, '.sony-intake.lock');
  await idle();
  await unchanged(imports);
  await mkdir(lock, {mode: 0o700});
  let stage;
  try {
    const hash = await digest(source.file);
    await sourceStable(source);
    if (args['expect-sha256'] && hash !== args['expect-sha256'])
      throw new Error('Selected media does not match the expected original SHA-256.');
    const xmlHash = sidecar && (await digest(sidecar.file));
    if (sidecar) await sourceStable(sidecar);
    await unchanged(imports);
    await mkdir(root, {mode: 0o700}).catch((e) => {
      if (e.code !== 'EEXIST') throw e;
    });
    await directory(root);
    const dest = path.join(root, hash);
    const existing = await lstat(dest).catch(nullable);
    const proof = {
      version: 1,
      source: provider.source,
      kind: image.test(name) ? 'image' : 'video',
      sourceName: name,
      bytes: source.st.size,
      sha256: hash,
      sourceFingerprint: sig(source.st),
      sidecar: sidecar ? {name: sidecars[0], sha256: xmlHash, fingerprint: sig(sidecar.st)} : null,
    };
    if (existing) {
      await directory(dest);
      const receiptPath = (await member(dest, 'intake-receipt.json', 64 * 1024)).file;
      const receipt = JSON.parse(await readFile(receiptPath, 'utf8'));
      const expected = receipt.archiveCameraCopy
        ? await member(imports.abs, receipt.archiveCameraCopy)
        : await member(dest, receipt.sourceName);
      if (
        receipt.sha256 !== hash ||
        receipt.bytes !== proof.bytes ||
        (await digest(expected.file)) !== hash
      )
        throw new Error('Existing archive does not match its receipt.');
      if (sidecar && receipt.sidecar?.sha256 !== xmlHash)
        throw new Error(
          'New or changed sidecar needs review; existing receipt and originals unchanged.',
        );
      if (
        receipt.sidecar &&
        (await digest((await member(dest, receipt.sidecar.name, 8 * 1024 ** 2)).file)) !==
          receipt.sidecar.sha256
      )
        throw new Error('Archived sidecar no longer matches its receipt.');
      const alias = [
        proof.source,
        name,
        proof.sourceFingerprint,
        proof.sidecar?.fingerprint ?? null,
      ];
      const original = [
        receipt.source,
        receipt.sourceName,
        receipt.sourceFingerprint,
        receipt.sidecar?.fingerprint ?? null,
      ];
      const seen = (receipt.observedSources ?? []).map((row) =>
        row.length === 3 ? [receipt.source, ...row] : row,
      );
      if (
        (args.next || provider.images) &&
        ![original, ...seen].some((row) => JSON.stringify(row) === JSON.stringify(alias))
      ) {
        if (seen.length >= 100)
          throw new Error('Review unusually many source names for these same bytes.');
        const replacement = path.join(dest, '.receipt-' + randomUUID());
        await unchanged(imports);
        await idle();
        await writeFile(
          replacement,
          JSON.stringify({...receipt, observedSources: [...seen, alias]}, null, 2),
          {flag: 'wx', mode: 0o600},
        );
        await rename(replacement, receiptPath);
      }
      console.log(JSON.stringify({outcome: 'already-present', sha256: hash}));
      return;
    }
    await idle();
    const reusable = video.test(name)
      ? await existingCameraCopy(imports, hash, source.st.size)
      : null;
    const free = await statfs(imports.abs);
    if (
      free.bsize * free.bavail <
      reserve + (reusable ? 0 : source.st.size) + (sidecar?.st.size ?? 0)
    )
      throw new Error('Import held to preserve 10 GiB free on archive.');
    stage = path.join(root, '.part-' + randomUUID());
    await mkdir(stage, {mode: 0o700});
    if (!reusable) await copyVerified(source, path.join(stage, name), hash);
    if (sidecar) await copyVerified(sidecar, path.join(stage, sidecars[0]), xmlHash);
    await writeFile(
      path.join(stage, 'intake-receipt.json'),
      JSON.stringify(
        {
          ...proof,
          archiveCameraCopy: reusable,
          archiveFingerprint: sig(
            (await member(reusable ? imports.abs : stage, reusable ?? name)).st,
          ),
          archiveSidecarFingerprint: sidecar ? sig((await member(stage, sidecars[0])).st) : null,
          importedAt: new Date().toISOString(),
        },
        null,
        2,
      ),
      {flag: 'wx', mode: 0o600},
    );
    await sourceStable(source);
    await unchanged(inbox);
    await unchanged(imports);
    await directory(root);
    await idle();
    await rename(stage, dest);
    stage = null;
    console.log(
      JSON.stringify({outcome: reusable ? 'reused-camera-import' : 'imported', sha256: hash}),
    );
  } finally {
    await unchanged(imports);
    if (stage) await rm(stage, {recursive: true, force: true});
    await rmdir(lock);
  }
}
await run().catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});
