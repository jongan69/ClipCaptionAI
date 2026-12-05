import {indexingCoverage} from './lib-firevault-coverage.mjs';
import path from 'node:path';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {curateLibrary} from './lib-firevault-policy.mjs';
import {rankEvidence} from './lib-firevault-transcript-search.mjs';

export function sourceContext(asset, saved = null, policy = {}) {
  const identity = reviewIdentity(asset);
  const current = saved?.identity === identity ? saved : null;
  const folderEpisode =
    (asset.relative || asset.folder || '').match(/^Episodes\/([^/]+)/)?.[1] ?? '';
  const defaults = {
    episode: folderEpisode,
    event:
      Object.entries(policy?.eventHints ?? {}).find(([term]) =>
        `${asset.name} ${asset.folder}`.toLowerCase().includes(term.toLowerCase()),
      )?.[1] ?? '',
    people: [],
    tags: [],
    notes: '',
    correction: '',
    status: 'none',
  };
  const labels = Object.fromEntries(
    Object.entries(defaults).map(([key, value]) => [key, current?.[key] ?? value]),
  );
  return {
    ...labels,
    assetId: asset.id,
    identity,
    revision: saved?.revision ?? 0,
    stale: Boolean(saved && !current),
    provenance: current
      ? 'editor source context'
      : 'filename/folder context; not proof of visible people',
  };
}
function validate(input) {
  if (
    !input ||
    !/^[a-f0-9]{32}$/.test(input.assetId ?? '') ||
    !/^[a-f0-9]{64}$/.test(input.identity ?? '') ||
    !Number.isSafeInteger(input.revision) ||
    input.revision < 0
  )
    throw new Error('Invalid source revision');
  for (const key of ['episode', 'event', 'notes', 'correction'])
    if (
      typeof input[key] !== 'string' ||
      input[key].length > (key === 'episode' || key === 'event' ? 200 : 2000)
    )
      throw new Error('Invalid context text');
  for (const key of ['people', 'tags'])
    if (
      !Array.isArray(input[key]) ||
      input[key].length > 20 ||
      input[key].some((v) => typeof v !== 'string' || !v.trim() || v.length > 100)
    )
      throw new Error('Invalid context labels');
  if (
    !['none', 'open', 'resolved'].includes(input.status) ||
    (input.status !== 'none' && !input.correction.trim())
  )
    throw new Error('Describe the correction before marking its status');
}
export async function createSourceContext({
  stateDirectory,
  catalog,
  moments,
  libraryPolicy = null,
  frameJobs = {list: () => []},
}) {
  const file = path.join(stateDirectory, 'source-context.json');
  let state = {version: 1, assets: {}, history: []},
    tail = Promise.resolve();
  try {
    state = JSON.parse(await readFile(file, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  if (state.version !== 1 || !state.assets || !Array.isArray(state.history))
    throw new Error('Invalid source context state');
  for (const row of Object.values(state.assets)) validate(row);
  const context = (asset) => sourceContext(asset, state.assets[asset.id], libraryPolicy);
  async function update(input) {
    validate(input);
    const task = tail.then(async () => {
      const {asset} = await catalog.resolve(input.assetId);
      if (reviewIdentity(asset) !== input.identity)
        throw new Error('Source changed; reload before correcting');
      if ((state.assets[input.assetId]?.revision ?? 0) !== input.revision)
        throw new Error('Correction changed on another device; reload');
      const next = structuredClone(state),
        previous = next.assets[input.assetId];
      if (previous) next.history.push(previous);
      const {assetId, identity, episode, event, people, tags, notes, correction, status} = input;
      next.assets[assetId] = {
        assetId,
        identity,
        episode,
        event,
        people,
        tags,
        notes,
        correction,
        status,
        revision: input.revision + 1,
        updatedAt: new Date().toISOString(),
      };
      const temp = file + '.' + randomUUID() + '.tmp';
      await writeFile(temp, JSON.stringify(next), {mode: 0o600});
      await rename(temp, file);
      state = next;
      return context(asset);
    });
    tail = task.catch(() => {});
    return task;
  }
  async function search({query = '', offset = 0, corrections = 'all'} = {}) {
    if (
      !Number.isSafeInteger(offset) ||
      offset < 0 ||
      !['all', 'open', 'resolved', 'stale'].includes(corrections)
    )
      throw new Error('Invalid search filter');
    const assets = curateLibrary(catalog.all(), libraryPolicy).items;
    const found = await moments.search('', {unlimited: true});
    const grouped = new Map();
    for (const row of found.items) {
      if (!row.available || row.stale) continue;
      if (!grouped.has(row.assetId)) grouped.set(row.assetId, []);
      grouped.get(row.assetId).push(row);
    }
    const rows = assets
      .map((asset) => {
        const labels = context(asset),
          evidence = grouped.get(asset.id) ?? [];
        return {
          assetId: asset.id,
          assetName: asset.name,
          folder: asset.folder,
          start: 0,
          context: labels,
          available: !asset.offline,
          summary: [
            asset.name,
            asset.folder,
            labels.episode,
            labels.event,
            ...labels.people,
            ...labels.tags,
            labels.notes,
          ].join(' '),
          contextText: evidence
            .map((r) =>
              [r.summary, r.contextText, ...(r.people ?? []), ...(r.tags ?? []), r.location]
                .filter(Boolean)
                .join(' '),
            )
            .join(' '),
          evidenceCount: evidence.length,
          moments: rankEvidence(evidence, query, libraryPolicy?.searchAliases).slice(0, 5),
          media: asset.offline ? null : `/media/${asset.id}`,
        };
      })
      .filter(
        (r) =>
          corrections === 'all' ||
          (corrections === 'stale' ? r.context.stale : r.context.status === corrections),
      );
    const matches = rankEvidence(rows, query, libraryPolicy?.searchAliases).filter(
      (r) => !r.relevance.unmatchedTerms.length,
    );
    return {
      items: matches.slice(offset, offset + 30),
      total: matches.length,
      offset,
      coverage: {
        ...found.coverage,
        activeLibraryAssets: assets.length,
        audio: (() => {
          const totals = indexingCoverage(assets, frameJobs.list());
          delete totals.rows;
          return totals;
        })(),
      },
      corrections: {
        open: assets.filter((a) => context(a).status === 'open').length,
        stale: assets.filter((a) => context(a).stale).length,
      },
      warning:
        'Source context connects an episode or event; it does not prove a person appears in every shot. Unindexed footage can still contain relevant moments.',
    };
  }
  return {context, update, search};
}
