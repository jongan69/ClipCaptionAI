import {storySchema} from './lib-firevault-story-schema.mjs';
import path from 'node:path';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import {localStoryCompletion} from './ai-provider.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {semanticCandidates, validateStorySelection} from './lib-firevault-story-search.mjs';
import {visualCapacity} from './lib-firevault-visual-indexer.mjs';
import {assembleStory} from './lib-firevault-story-render.mjs';
export async function createStories({
  stateDirectory,
  directory,
  catalog,
  reviews,
  moments,
  generations,
  blocked = () => false,
  complete = localStoryCompletion,
  assemble = assembleStory,
  capacity = visualCapacity,
}) {
  const file = path.join(stateDirectory, 'stories.json');
  let records = [],
    planning = false,
    assembling = false,
    ticking = false;
  try {
    const saved = JSON.parse(await readFile(file, 'utf8'));
    if (saved.version !== 1 || !Array.isArray(saved.records))
      throw new Error('Unsupported story state');
    records = saved.records;
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  let tail = Promise.resolve();
  function save() {
    const content = JSON.stringify({version: 1, records});
    const task = tail.then(async () => {
      await writeFile(file + '.tmp', content, {mode: 0o600});
      await rename(file + '.tmp', file);
    });
    tail = task.catch(() => {});
    return task;
  }
  for (const row of records)
    if (['rendering', 'assembling'].includes(row.status)) {
      row.status = 'failed';
      row.error = 'Interrupted story export. Create a fresh plan; partial outputs are not ready.';
    }
  await save();
  async function exclusive(task) {
    if (planning || assembling || blocked())
      throw new Error('Media or local AI worker busy. Try again shortly.');
    planning = true;
    try {
      const pressure = await capacity();
      if (pressure) throw new Error(pressure);
      return await task();
    } finally {
      planning = false;
    }
  }
  const search = (prompt) =>
    exclusive(() => semanticCandidates(prompt, moments, reviews, catalog, complete));
  async function plan({prompt, targetSeconds = 60}) {
    if (!Number.isFinite(targetSeconds) || targetSeconds < 10 || targetSeconds > 600)
      throw new Error('Choose 10–600 seconds');
    return exclusive(async () => {
      const found = await semanticCandidates(prompt, moments, reviews, catalog, complete);
      const value = found.candidates.length
        ? await complete(
            'Plan an evidence-backed video. Select complete candidate ranges in story order; never invent or alter keys. Return {shots:[{key,role,reason}],gaps:string[]}. Roles: hook, setup, progression, payoff, support. Use only relevant candidates, no overlapping or repeated moments, at most twelve. Total duration must stay within targetSeconds. Missing footage or unsupported requested claims belong in gaps. Speech is not proof of visible people/actions. Respect editor notes; do not force a payoff. This is a draft, never publishing approval.',
            {
              prompt,
              targetSeconds,
              candidates: found.candidates.map((c) => ({
                key: c.key,
                duration: c.end - c.start,
                summary: c.summary?.slice(0, 400),
                people: c.people,
                confirmed: c.confirmed,
                evidenceKind: c.evidenceKind,
                editorNotes: c.editorNotes?.slice(0, 300),
                storyRole: c.storyRole,
              })),
            },
            storySchema(found.candidates.map((c) => c.key)),
          )
        : {
            shots: [],
            gaps: [
              'No indexed evidence matches this concept. Index more sources or broaden the prompt.',
            ],
          };
      const selected = validateStorySelection(value, found.candidates, targetSeconds);
      const row = {
        id: randomUUID(),
        prompt,
        targetSeconds,
        ...selected,
        coverage: found.coverage,
        queries: found.queries,
        status: 'draft',
        createdAt: new Date().toISOString(),
        percent: 0,
        warning:
          'AI story draft. Verify identities, chronology, claims and color before rendering. Gaps remain unfilled.',
      };
      records.push(row);
      await save();
      return structuredClone(row);
    });
  }
  async function revise({id, keys}) {
    const original = records.find((r) => r.id === id);
    if (
      !original ||
      !Array.isArray(keys) ||
      !keys.length ||
      keys.length > 12 ||
      new Set(keys).size !== keys.length
    )
      throw new Error('Choose unique shots from an existing plan');
    const shots = keys.map((key) => original.shots.find((s) => s.key === key));
    if (shots.some((s) => !s)) throw new Error('Unknown story shot');
    const row = {
      ...structuredClone(original),
      id: randomUUID(),
      parentId: id,
      shots,
      duration: shots.reduce((n, s) => n + s.end - s.start, 0),
      status: 'draft',
      percent: 0,
      createdAt: new Date().toISOString(),
    };
    for (const key of ['segmentIds', 'media', 'completedAt', 'error', 'stage']) delete row[key];
    await validateSources(row);
    records.push(row);
    await save();
    return structuredClone(row);
  }
  async function validateSources(row) {
    for (const shot of row.shots) {
      const {asset} = await catalog.resolve(shot.assetId);
      const review = reviews.decorate(asset).review;
      if (
        reviewIdentity(asset) !== shot.identity ||
        review.revision !== shot.reviewRevision ||
        ['rejected', 'changes-requested'].includes(review.decision)
      )
        throw new Error('Source or review changed; create a fresh story plan');
    }
  }
  let submitting = false;
  async function render(input) {
    if (submitting) throw new Error('Story submission in progress; retry');
    submitting = true;
    try {
      return await acceptRender(input);
    } finally {
      submitting = false;
    }
  }
  async function acceptRender({id, acknowledgeGaps = false}) {
    const row = records.find((r) => r.id === id);
    if (!row) throw new Error('Story plan not found');
    if (['rendering', 'assembling', 'ready'].includes(row.status)) return structuredClone(row);
    if (row.status !== 'draft' || !row.shots.length)
      throw new Error('A nonempty draft is required');
    if (row.gaps.length && acknowledgeGaps !== true)
      throw new Error('Review and acknowledge missing footage first');
    if (records.some((r) => ['rendering', 'assembling'].includes(r.status)))
      throw new Error('Another story is rendering');
    await validateSources(row);
    row.segmentIds = row.shots.map(() => randomUUID());
    row.status = 'rendering';
    row.stage = 'rendering-segments';
    await save();
    return structuredClone(row);
  }
  async function advance(row) {
    await validateSources(row);
    const segments = [];
    for (const [index, shot] of row.shots.entries()) {
      const id = row.segmentIds[index];
      const existing = generations.list().find((r) => r.id === id);
      if (!existing) {
        await generations.add(
          shot.assetId,
          `Story ${row.id}: ${shot.role}`,
          {start: shot.start, end: shot.end, mute: false},
          id,
        );
        return;
      }
      if (existing.status === 'failed')
        throw new Error(`Segment ${index + 1} failed: ${existing.error}`);
      if (existing.status !== 'ready') {
        row.percent = Math.floor(((index + (existing.percent || 0) / 100) / row.shots.length) * 80);
        return;
      }
      segments.push({...(await generations.resolve(id)), duration: shot.end - shot.start});
    }
    if (blocked() || (await capacity())) return;
    assembling = true;
    row.status = 'assembling';
    row.stage = 'assembling-review';
    await save();
    try {
      await assemble({
        directory,
        id: row.id,
        segments,
        onProgress: (p) => {
          row.percent = 80 + p * 0.19;
        },
      });
      await validateSources(row);
      await generations.registerStory(row);
      row.status = 'ready';
      row.stage = 'ready-for-human-review';
      row.percent = 100;
      row.media = `/generated/${row.id}`;
      row.completedAt = new Date().toISOString();
    } finally {
      assembling = false;
    }
  }
  async function tick() {
    if (ticking || planning || assembling) return;
    const row = records.find((r) => r.status === 'rendering');
    if (!row) return;
    ticking = true;
    try {
      await advance(row);
    } catch (error) {
      row.status = 'failed';
      row.error = error.message;
    } finally {
      try {
        await save();
      } finally {
        ticking = false;
      }
    }
  }
  return {
    search,
    plan,
    revise,
    render,
    tick,
    busy: () => planning || assembling,
    list: () => structuredClone(records).reverse(),
  };
}
