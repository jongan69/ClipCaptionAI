import path from 'node:path';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {localStoryCompletion} from './ai-provider.mjs';
import {visualCapacity} from './lib-firevault-visual-indexer.mjs';
import {
  editingPurposes,
  purposeKey,
  classifyPurpose,
  initialPurpose,
} from './lib-firevault-purpose-model.mjs';
import {curateLibrary} from './lib-firevault-policy.mjs';
import {rankEvidence} from './lib-firevault-transcript-search.mjs';
import {diverseMoments} from './lib-firevault-story-search.mjs';
function qualitySummary(analysis) {
  return {
    screened: analysis?.status === 'ready',
    flags: analysis?.report?.flags ?? [],
    coverage: analysis?.report?.coverage ?? 'Not screened',
  };
}
function feedbackSummary(record, labels) {
  const feedback = record.feedback ?? {revision: 0, preference: 'neutral', notes: ''};
  return {
    categories: feedback.categories ?? labels.map((l) => l.category),
    confirmed: Boolean(record.feedback) || labels.some((l) => l.confirmed),
    revision: feedback.revision,
    preference: feedback.preference,
    notes: feedback.notes,
  };
}
export async function createPurposes({
  stateDirectory,
  moments,
  catalog,
  reviews,
  libraryPolicy = null,
  quality = () => null,
  busy = () => false,
  capacity = visualCapacity,
  complete = localStoryCompletion,
  now = () => Date.now(),
}) {
  const file = path.join(stateDirectory, 'editing-purposes.json');
  let state = {version: 1, records: {}, history: []};
  try {
    state = JSON.parse(await readFile(file, 'utf8'));
  } catch (e) {
    if (e.code !== 'ENOENT') throw e;
  }
  if (
    state.version !== 1 ||
    !state.records ||
    Array.isArray(state.records) ||
    !Array.isArray(state.history)
  )
    throw new Error('Invalid editing-purpose state');
  for (const r of Object.values(state.records))
    if (r.status === 'running') {
      r.status = 'failed';
      r.error = 'Interrupted classification';
    }
  let running = false,
    tail = Promise.resolve(),
    status = {phase: 'waiting', message: 'Waiting for indexed evidence'};
  function commit(change = () => {}) {
    const task = tail.then(async () => {
      const next = structuredClone(state);
      change(next);
      const temp = file + '.' + randomUUID() + '.tmp';
      await writeFile(temp, JSON.stringify(next), {mode: 0o600});
      await rename(temp, file);
      state = next;
    });
    tail = task.catch(() => {});
    return task;
  }
  await commit();
  async function evidenceRows() {
    const result = await moments.search('', {unlimited: true});
    const assets = new Map(curateLibrary(catalog.all(), libraryPolicy).items.map((a) => [a.id, a]));
    return {
      ...result,
      items: result.items.filter((r) => r.available && !r.stale && assets.has(r.assetId)),
      assets,
    };
  }
  function decorate(row, asset) {
    const key = purposeKey(row),
      record = state.records[key] ?? {};
    const labels = record.labels ?? initialPurpose(row),
      feedback = feedbackSummary(record, labels);
    const review = reviews.decorate(asset).review;
    const analysis = quality(asset);
    return {
      ...row,
      purposeId: key,
      editing: {
        ...feedback,
        labels,
        status: record.status ?? (labels.some((l) => l.confirmed) ? 'ready' : 'pending'),
        error: record.error ?? null,
        blocked:
          (!review.stale && ['rejected', 'changes-requested'].includes(review.decision)) ||
          feedback.preference === 'avoid',
        shortlisted: !review.stale && review.decision === 'shortlisted',
        quality: qualitySummary(analysis),
        warning:
          row.evidenceKind === 'ai-visual-suggestion'
            ? 'Single sampled frame; watch the surrounding footage before choosing a range.'
            : 'Suggested editing use; verify context and source quality.',
      },
    };
  }
  function enrich(rows) {
    const byId = new Map(catalog.all().map((a) => [a.id, a]));
    return rows.map((r) => (byId.has(r.assetId) ? decorate(r, byId.get(r.assetId)) : r));
  }
  async function read({category = 'all', query = '', offset = 0, includeAvoided = false} = {}) {
    if (
      !['all', ...editingPurposes].includes(category) ||
      !Number.isSafeInteger(offset) ||
      offset < 0 ||
      typeof includeAvoided !== 'boolean'
    )
      throw new Error('Invalid selects filter');
    const data = await evidenceRows();
    const all = data.items.map((r) => decorate(r, data.assets.get(r.assetId)));
    let matches = rankEvidence(all, query, libraryPolicy?.searchAliases).filter(
      (r) =>
        (category === 'all' || r.editing.categories.includes(category)) &&
        (includeAvoided || !r.editing.blocked),
    );
    matches.sort(
      (a, b) =>
        Number(b.editing.preference === 'preferred') -
          Number(a.editing.preference === 'preferred') ||
        Number(b.editing.confirmed) - Number(a.editing.confirmed) ||
        Number(b.editing.shortlisted) - Number(a.editing.shortlisted) ||
        Number(b.editing.quality.screened && !b.editing.quality.flags.length) -
          Number(a.editing.quality.screened && !a.editing.quality.flags.length) ||
        b.relevance.score - a.relevance.score,
    );
    const distinct = diverseMoments(matches, 10000),
      buckets = new Map();
    for (const row of distinct) {
      if (!buckets.has(row.assetId)) buckets.set(row.assetId, []);
      buckets.get(row.assetId).push(row);
    }
    const varied = [];
    while (varied.length < distinct.length)
      for (const rows of buckets.values()) if (rows.length) varied.push(rows.shift());
    return {
      categories: editingPurposes,
      items: varied.slice(offset, offset + 30),
      total: varied.length,
      matchingBeforeConsolidation: matches.length,
      offset,
      coverage: data.coverage,
      classification: {
        ...status,
        current: all.length,
        classified: all.filter((r) => r.editing.status === 'ready').length,
        pending: all.filter((r) => r.editing.status === 'pending').length,
        failed: all.filter((r) => r.editing.status === 'failed').length,
        corrected: all.filter((r) => r.editing.confirmed).length,
      },
      ranking:
        'Editor preferences, confirmations, source shortlist, sampled technical checks, relevance; then source diversity. Not a prediction of engagement.',
    };
  }
  async function update(input) {
    if (
      !input ||
      typeof input.id !== 'string' ||
      !Array.isArray(input.categories) ||
      input.categories.length > 7 ||
      new Set(input.categories).size !== input.categories.length ||
      input.categories.some((c) => !editingPurposes.includes(c)) ||
      !['neutral', 'preferred', 'avoid'].includes(input.preference) ||
      typeof input.notes !== 'string' ||
      input.notes.length > 1000 ||
      !Number.isSafeInteger(input.revision) ||
      input.revision < 0
    )
      throw new Error('Invalid selects correction');
    const data = await evidenceRows();
    const row = data.items.find((r) => purposeKey(r) === input.id);
    if (!row) throw new Error('Evidence changed or source offline; reload');
    if (reviewIdentity((await catalog.resolve(row.assetId)).asset) !== row.identity)
      throw new Error('Source changed; reload');
    await commit((next) => {
      const previous = next.records[input.id] ?? {};
      if ((previous.feedback?.revision ?? 0) !== input.revision)
        throw new Error('Correction changed on another device; reload');
      const feedback = {
        categories: input.categories,
        preference: input.preference,
        notes: input.notes,
        revision: input.revision + 1,
        at: new Date(now()).toISOString(),
      };
      if (previous.feedback) next.history.push({id: input.id, feedback: previous.feedback});
      next.records[input.id] = {
        ...previous,
        assetId: row.assetId,
        identity: row.identity,
        feedback,
      };
    });
    return decorate(row, data.assets.get(row.assetId));
  }
  async function tick() {
    if (running) return;
    running = true;
    try {
      const reason = busy() ? 'Waiting for active media workers' : await capacity();
      if (reason) {
        status = {phase: 'waiting', message: reason};
        return;
      }
      const today = new Date(now()).toISOString().slice(0, 10);
      if (Object.values(state.records).filter((r) => r.at?.startsWith(today)).length >= 1440) {
        status = {phase: 'budget', message: 'Daily classification allowance reached (1440)'};
        return;
      }
      const data = await evidenceRows();
      const attempts = new Map();
      for (const r of Object.values(state.records))
        attempts.set(r.assetId, (attempts.get(r.assetId) || 0) + (r.attempts || 0));
      const rows = data.items
        .filter((r) => !initialPurpose(r).some((l) => l.confirmed))
        .sort((a, b) => (attempts.get(a.assetId) || 0) - (attempts.get(b.assetId) || 0));
      const row = rows.find((r) => {
        const s = state.records[purposeKey(r)];
        return (
          !s?.feedback &&
          s?.status !== 'ready' &&
          (s?.attempts ?? 0) < 2 &&
          (!s?.at || now() - Date.parse(s.at) > 300000)
        );
      });
      if (!row) {
        status = {
          phase: 'caught-up',
          message: 'Available evidence classified, corrected, or explicitly failed',
        };
        return;
      }
      const key = purposeKey(row);
      await commit((next) => {
        const old = next.records[key];
        next.records[key] = {
          ...old,
          status: 'running',
          attempts: (old?.attempts ?? 0) + 1,
          assetId: row.assetId,
          identity: row.identity,
          at: new Date(now()).toISOString(),
        };
      });
      status = {
        phase: 'classifying',
        assetId: row.assetId,
        message: 'Assessing editing uses of one indexed moment',
      };
      try {
        if (reviewIdentity((await catalog.resolve(row.assetId)).asset) !== row.identity)
          throw new Error('Source changed before classification');
        const labels = await classifyPurpose(row, complete);
        if (reviewIdentity((await catalog.resolve(row.assetId)).asset) !== row.identity)
          throw new Error('Source changed during classification');
        if (!(await evidenceRows()).items.some((r) => purposeKey(r) === key))
          throw new Error('Evidence changed during classification');
        await commit((next) => {
          next.records[key] = {...next.records[key], status: 'ready', labels, error: null};
        });
        status = {phase: 'waiting', message: 'Editing-purpose evidence saved'};
      } catch (e) {
        await commit((next) => {
          next.records[key] = {...next.records[key], status: 'failed', error: e.message};
        });
        status = {phase: 'error', message: e.message};
      }
    } catch (e) {
      status = {phase: 'error', message: e.message};
    } finally {
      running = false;
    }
  }
  return {read, update, enrich, tick, busy: () => running, status: () => ({...status})};
}
