import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {stat, readFile} from 'node:fs/promises';
import {spawn, execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {curateLibrary} from './lib-firevault-policy.mjs';
import {organizeReview} from './lib-firevault-organize.mjs';
const exec = promisify(execFile);
export async function localNetworkNames(aliases = []) {
  const {stdout} = await exec('/usr/sbin/scutil', ['--get', 'LocalHostName'], {timeout: 3000});
  return [...new Set([stdout.trim().toLowerCase() + '.local', ...aliases])];
}
const binary = fileURLToPath(
  new URL('../rust/firevault/target/release/firevault-files', import.meta.url),
);
export function selectFiles(items) {
  const candidates = items.filter(
    (item) => !item.offline && !item.review?.stale && item.review?.decision !== 'rejected',
  );
  const chosen = new Map(
    organizeReview(candidates).items.map((item) => [item.id, {item, group: '01 Review needed'}]),
  );
  const episodes = new Map();
  for (const item of candidates) {
    if (item.source === 'edit' && item.status !== 'ready') continue;
    if (item.review?.decision === 'shortlisted') {
      chosen.set(item.id, {
        item,
        group: item.review.role === 'raw' ? '04 Selected sources' : '02 Shortlisted edits',
      });
    } else if (item.source === 'local' && /^Episodes\/[^/]+\/Finals$/.test(item.folder)) {
      const previous = episodes.get(item.folder);
      if (!previous || item.modified > previous.modified) episodes.set(item.folder, item);
    }
  }
  for (const item of episodes.values())
    if (!chosen.has(item.id)) chosen.set(item.id, {item, group: '03 Episode cuts'});
  return [...chosen.values()];
}
function run(input) {
  return new Promise((resolve, reject) => {
    const child = spawn(binary, [], {stdio: ['pipe', 'pipe', 'pipe']});
    let output = '',
      error = '';
    const timer = setTimeout(() => child.kill(), 120000);
    child.stdout.on('data', (chunk) => {
      output += chunk;
      if (output.length > 4 * 1024 * 1024) child.kill();
    });
    child.stderr.on('data', (chunk) => {
      error = (error + chunk).slice(-1000);
    });
    child.on('error', (err) => {
      clearTimeout(timer);
      reject(err);
    });
    child.stdin.on('error', (err) => {
      error = err.message;
    });
    child.on('close', (code) => {
      clearTimeout(timer);
      if (code !== 0) return reject(new Error(error || 'Files projection failed.'));
      try {
        resolve(JSON.parse(output));
      } catch (err) {
        reject(err);
      }
    });
    child.stdin.end(JSON.stringify(input));
  });
}
export async function createFilesLibrary({
  root,
  stateDirectory,
  catalog,
  generations,
  reviews,
  libraryPolicy,
  webPort,
}) {
  const directory = path.join(root, 'FireVault', 'Review Library');
  const state = path.join(stateDirectory, 'files-projection.json');
  let pending = null,
    lastRun = 0;
  let status = {phase: 'waiting', updatedAt: null, count: 0, skipped: [], error: null, items: []};
  const configFile = path.join(stateDirectory, 'files-sharing.json');
  async function connection() {
    let config = {};
    try {
      config = JSON.parse(await readFile(configFile, 'utf8'));
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
    const {stdout} = await exec('/usr/sbin/scutil', ['--get', 'LocalHostName'], {timeout: 3000});
    const hostname = stdout.trim();
    const {stdout: shares} = await exec('/usr/sbin/sharing', ['-l', '-f', 'json'], {timeout: 3000});
    const share = JSON.parse(shares).FireVault;
    return {
      hostname,
      web: webPort ? `http://${hostname}.local:${webPort}` : null,
      smb: `smb://${hostname}.local/FireVault`,
      shareConfigured: share?.path === directory && share.smb_shared === 1,
      account: config.account ?? null,
      authorizationRequired: !config.configured,
      readOnly: true,
    };
  }
  async function refresh() {
    await catalog.online();
    const generated = generations
      .list()
      .filter((row) => row.status === 'ready' && !row.storyId)
      .map((row) => ({
        ...row,
        source: 'edit',
        name: row.sourceName,
        modified: Date.parse(row.createdAt),
      }));
    const all = [...catalog.all(), ...generated].map(reviews.decorate);
    const chosen = selectFiles(curateLibrary(all, libraryPolicy).items);
    const items = [],
      display = [],
      skipped = [];
    for (const {item, group} of chosen) {
      try {
        const resolved = await (item.source === 'edit' ? generations : catalog).resolve(item.id);
        const info = await stat(resolved.file, {bigint: true});
        items.push({
          id: item.id,
          source: resolved.file,
          name: item.name.replace(/\.[^.]+$/, ''),
          group,
          bytes: Number(info.size),
          modifiedNs: String(info.mtimeNs),
        });
        display.push({...item, filesGroup: group});
      } catch (error) {
        skipped.push(`${item.id}: ${error.message}`);
      }
    }
    const sources = [
      'Episodes',
      'Short Videos',
      'Roadrunner Clipping Work',
      'FireVault/Uploads',
      'FireVault/Imports',
      'FireVault/firevault',
    ].map((folder) => path.join(root, folder));
    const result = await run({
      root,
      directory,
      recovery: path.join(root, 'FireVault', 'Share Recovery'),
      state,
      sources,
      items,
      sharingAccount: await readFile(configFile, 'utf8')
        .then((text) => {
          const config = JSON.parse(text);
          return config.configured ? config.account : null;
        })
        .catch((error) => {
          if (error.code === 'ENOENT') return null;
          throw error;
        }),
    });
    const published = new Map(result.entries.map((entry) => [entry.id, entry.relative]));
    status = {
      phase: 'ready',
      updatedAt: new Date().toISOString(),
      count: result.entries.length,
      skipped: [...skipped, ...result.skipped],
      recovered: result.recovered,
      error: null,
      items: display
        .filter((item) => published.has(item.id))
        .map((item) => ({...item, filesRelative: published.get(item.id)})),
    };
    return status;
  }
  function tick(force = false) {
    if (pending) return pending;
    if (!force && Date.now() - lastRun < 60000) return Promise.resolve(status);
    lastRun = Date.now();
    status = {...status, phase: 'updating'};
    pending = refresh()
      .catch((error) => {
        status = {...status, phase: 'error', error: error.message};
        return status;
      })
      .finally(() => {
        pending = null;
      });
    return pending;
  }
  return {tick, read: async () => ({...status, connection: await connection()})};
}
