import {curateLibrary} from './lib-firevault-policy.mjs';
import {storySchema} from './lib-firevault-story-schema.mjs';
import path from 'node:path';
import {readFile, writeFile, rename} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import {localStoryCompletion} from './ai-provider.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {semanticCandidates, validateStorySelection} from './lib-firevault-story-search.mjs';
import {visualCapacity} from './lib-firevault-visual-indexer.mjs';
import {assembleStory} from './lib-firevault-story-render.mjs';
function finishingWarnings(evidence) {
  return evidence.flatMap((item) =>
    !item.report
      ? ['A segment has no finishing report; inspect its image and audio.']
      : item.report.color?.status === 'needs-profile-review'
        ? [item.report.color.reason]
        : [],
  );
}
export async function createStories({
  stateDirectory,
  directory,
  catalog,
  reviews,
  moments,
  libraryPolicy = null,
  purposes = null,
  sourceContext = () => null,
  generations,
  blocked = () => false,
  complete = localStoryCompletion,
  assemble = assembleStory,
  capacity = visualCapacity,
}) {
  const selectionCatalog = {all: () => curateLibrary(catalog.all(), libraryPolicy).items};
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
  for (const row of records)
    if (row.status === 'draft' && row.selectionVersion !== 4) {
      row.status = 'outdated';
      row.error = 'Create a new draft with the improved diversity and evidence checks';
    }
  for (const row of records)
    if (row.status === 'ready' && !row.qualityWarnings) {
      row.finishingEvidence = (row.segmentIds ?? []).map((id) => ({
        segmentId: id,
        report: generations.list().find((g) => g.id === id)?.finishing ?? null,
      }));
      row.qualityWarnings = finishingWarnings(row.finishingEvidence);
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
  const search = (prompt, purpose = 'all') =>
    exclusive(() =>
      semanticCandidates(
        prompt,
        moments,
        reviews,
        selectionCatalog,
        complete,
        purpose,
        (rows) => purposes?.enrich(rows) ?? rows,
      ),
    );
  async function plan({prompt, targetSeconds = 60, purpose = 'all'}) {
    if (!Number.isFinite(targetSeconds) || targetSeconds < 10 || targetSeconds > 600)
      throw new Error('Choose 10–600 seconds');
    return exclusive(async () => {
      const found = await semanticCandidates(
        prompt,
        moments,
        reviews,
        selectionCatalog,
        complete,
        purpose,
        (rows) => purposes?.enrich(rows) ?? rows,
      );
      const value = found.candidates.length
        ? await complete(
            'Plan an evidence-backed video. Gaps must be plain English descriptions of missing evidence, never candidate keys or IDs. Select complete candidate ranges in story order; never invent or alter keys. Return {shots:[{key,role,reason}],gaps:string[]}. Roles: hook, setup, progression, payoff, support. Use only relevant candidates, no overlapping or repeated moments, at most twelve. Total duration must stay within targetSeconds. Missing footage or unsupported requested claims belong in gaps. confirmed=false means unverified evidence, not absent speech. Speech is not proof of visible people/actions. Respect editor notes; do not force a payoff. This is a draft, never publishing approval.',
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
                sourceContext: c.sourceContext,
                editingUses: c.editing?.categories,
                editorPreference: c.editing?.preference,
                editorCorrection: c.editing?.notes?.slice(0, 300),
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
      if (found.sampledOnlyCount)
        selected.gaps.push(
          `${found.sampledOnlyCount} indexed source samples need usable clip ranges reviewed in Editing selects; isolated stills were not used as video shots.`,
        );
      const row = {
        id: randomUUID(),
        selectionVersion: 4,
        prompt,
        targetSeconds,
        purpose,
        ...selected,
        coverage: found.coverage,
        queries: found.queries,
        candidateCount: found.candidates.length,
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
    const annotated = row.shots.filter((s) => s.revision !== undefined);
    const evidence = annotated.length ? (await moments.search('', {unlimited: true})).items : [];
    for (const shot of annotated) {
      const current = evidence.find(
        (s) =>
          s.assetId === shot.assetId &&
          s.identity === shot.identity &&
          s.start === shot.start &&
          s.end === shot.end &&
          s.evidenceKind === shot.evidenceKind,
      );
      if (!current || current.revision !== shot.revision)
        throw new Error('Moment annotation changed; create a fresh story plan');
    }
    for (const shot of row.shots) {
      const currentPurpose = purposes?.enrich([shot])[0]?.editing;
      if (
        currentPurpose &&
        (currentPurpose.blocked || currentPurpose.revision !== (shot.editing?.revision ?? 0))
      )
        throw new Error('Editing preference changed; create a fresh story plan');
      const {asset} = await catalog.resolve(shot.assetId);
      const context = sourceContext(asset);
      if (
        context &&
        (context.status === 'open' ||
          context.stale ||
          context.revision !== (shot.sourceContext?.revision ?? 0))
      )
        throw new Error(
          'Source context changed or needs correction; review and create a fresh story plan',
        );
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
    row.finishingEvidence = [];
    for (const [index, shot] of row.shots.entries()) {
      const id = row.segmentIds[index];
      const existing = generations.list().find((r) => r.id === id);
      if (!existing) {
        await generations.add(
          shot.assetId,
          `Story ${row.id}: ${shot.role}`,
          {start: shot.start, end: shot.end, mute: false},
          id,
          {storyId: row.id},
        );
        return;
      }
      if (existing.status === 'failed')
        throw new Error(`Segment ${index + 1} failed: ${existing.error}`);
      if (existing.status !== 'ready') {
        row.percent = Math.floor(((index + (existing.percent || 0) / 100) / row.shots.length) * 80);
        return;
      }
      row.finishingEvidence.push({
        segmentId: id,
        assetId: shot.assetId,
        report: existing.finishing ?? null,
      });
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
      row.qualityWarnings = finishingWarnings(row.finishingEvidence);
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
  function metrics() {
    return {
      plans: records.length,
      noMatchPlans: records.filter((r) => r.candidateCount === 0).length,
      plansWithGaps: records.filter((r) => r.gaps.length).length,
      readyExports: records.filter((r) => r.status === 'ready').length,
      manuallyRevisedPlans: records.filter((r) => r.parentId).length,
      reviewedSources: catalog.all().filter((a) => reviews.decorate(a).review.revision > 0).length,
      warning: 'Workflow counts, not creative-quality scores or evidence of social performance',
    };
  }
  return {
    metrics,
    search,
    plan,
    revise,
    render,
    tick,
    busy: () => planning || assembling,
    list: () => structuredClone(records).reverse(),
  };
}
