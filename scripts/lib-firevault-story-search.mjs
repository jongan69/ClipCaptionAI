import {editingPurposes} from './lib-firevault-purpose-model.mjs';
import {querySchema} from './lib-firevault-story-schema.mjs';
import {createHash} from 'node:crypto';
import {rankEvidence} from './lib-firevault-transcript-search.mjs';
export const momentKey = (row) =>
  createHash('sha256')
    .update(JSON.stringify([row.assetId, row.identity, row.start, row.end]))
    .digest('hex');
function nearDuplicate(a, b) {
  const words = (text) => new Set((text ?? '').toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []);
  const left = words(a),
    right = words(b);
  if (Math.min(left.size, right.size) < 8) return false;
  const intersection = [...left].filter((w) => right.has(w)).length;
  return (
    intersection / (left.size + right.size - intersection) >=
    (Math.min(left.size, right.size) >= 12 ? 0.65 : 0.85)
  );
}
export function diverseMoments(rows, limit = 24) {
  const chosen = [],
    seen = new Set();
  for (const row of rows) {
    const text = row.summary?.toLowerCase().replace(/\W+/g, ' ').trim();
    if (!row.available || row.stale || (text && seen.has(text))) continue;
    if (chosen.some((p) => nearDuplicate(p.summary, row.summary))) continue;
    if (chosen.some((p) => p.assetId === row.assetId && p.start < row.end && p.end > row.start))
      continue;
    chosen.push({...row, key: momentKey(row)});
    if (text) seen.add(text);
    if (chosen.length >= limit) break;
  }
  return chosen;
}
export function reviewedEvidence(rows, reviews, catalog) {
  const assets = new Map(catalog.all().map((a) => [a.id, a]));
  return rows
    .flatMap((row) => {
      const asset = assets.get(row.assetId);
      if (!asset) return [];
      const review = reviews.decorate(asset).review;
      if (!review.stale && ['rejected', 'changes-requested'].includes(review.decision)) return [];
      return [
        {
          ...row,
          reviewRevision: review.revision,
          editorNotes: review.stale ? '' : review.notes,
          shortlisted: !review.stale && review.decision === 'shortlisted',
        },
      ];
    })
    .sort((a, b) => Number(b.shortlisted) - Number(a.shortlisted));
}
export async function semanticCandidates(
  prompt,
  moments,
  reviews,
  catalog,
  complete,
  purpose = 'all',
  enrich = (rows) => rows,
) {
  if (typeof prompt !== 'string' || prompt.trim().length < 3 || prompt.length > 500)
    throw new Error('Describe a concept in 3–500 characters');
  if (!['all', ...editingPurposes].includes(purpose)) throw new Error('Invalid editing purpose');
  const expanded = await complete(
    'Translate the editing request into up to six short search phrases describing possible relevant speech, actions or story beats. Preserve explicit names and constraints. Return {queries: string[]}. These are search hypotheses, not facts.',
    {prompt},
    querySchema,
  );
  if (
    !Array.isArray(expanded.queries) ||
    expanded.queries.length > 6 ||
    !expanded.queries.length ||
    expanded.queries.some((q) => typeof q !== 'string' || !q.trim() || q.length > 200)
  )
    throw new Error('Invalid semantic search expansion');
  const all = await moments.search('', {unlimited: true});
  const speechRequested = /\b(interview|dialogue|spoken|conversation)\b/i.test(prompt);
  const eligible = enrich(reviewedEvidence(all.items, reviews, catalog))
    .filter(
      (r) => !r.editing?.blocked && (purpose === 'all' || r.editing?.categories.includes(purpose)),
    )
    .filter((row) => !speechRequested || !/[♪♫]|\[(?:music|singing)\]/i.test(row.summary ?? ''));
  const usable = eligible.filter((r) => r.end - r.start >= 1);
  const results = [prompt, ...expanded.queries].flatMap((q) => rankEvidence(usable, q));
  results.sort(
    (a, b) =>
      Number(b.editing?.preference === 'preferred') -
        Number(a.editing?.preference === 'preferred') ||
      Number(b.shortlisted) - Number(a.shortlisted) ||
      b.relevance.score - a.relevance.score,
  );
  const quoted = [...prompt.matchAll(/"([^"\n]+)"/g)].map((m) => m[0]).join(' ');
  const candidates = diverseMoments(quoted ? rankEvidence(results, quoted) : results);
  return {
    prompt,
    purpose,
    sampledOnlyCount: eligible.length - usable.length,
    queries: expanded.queries,
    candidates,
    coverage: all.coverage,
    method: 'Local model semantic query expansion with grounded evidence retrieval; not exhaustive',
  };
}
const roles = ['hook', 'setup', 'progression', 'payoff', 'support'];
export function validateStorySelection(value, candidates, targetSeconds) {
  if (
    !value ||
    !Array.isArray(value.shots) ||
    value.shots.length > 12 ||
    !Array.isArray(value.gaps) ||
    value.gaps.length > 12 ||
    value.gaps.some(
      (g) =>
        typeof g !== 'string' || g.length > 500 || !/\s/.test(g) || /^[a-f0-9]{32,64}$/i.test(g),
    )
  )
    throw new Error('Invalid story structure');
  const byKey = new Map(candidates.map((c) => [c.key, c]));
  const shots = value.shots.map((shot) => {
    const source = byKey.get(shot.key);
    if (
      !source ||
      !Number.isFinite(source.start) ||
      !Number.isFinite(source.end) ||
      source.start < 0 ||
      source.end <= source.start ||
      !roles.includes(shot.role) ||
      typeof shot.reason !== 'string' ||
      !shot.reason.trim() ||
      shot.reason.length > 500
    )
      throw new Error('Story selected unsupported evidence');
    return {...source, role: shot.role, reason: shot.reason};
  });
  let duration = 0;
  const bounded = [],
    gaps = [...value.gaps];
  const unique = diverseMoments(shots);
  if (unique.length !== shots.length)
    gaps.push(
      'Repeated or overlapping proposed shots were removed. Review whether the remaining sequence still delivers the requested story.',
    );
  for (const shot of unique) {
    const seconds = shot.end - shot.start;
    if (seconds > 120 || duration + seconds > targetSeconds) {
      gaps.push(
        `Omitted ${shot.role} at ${shot.start.toFixed(2)}s from ${shot.assetId}: complete passage exceeds remaining duration budget. Revise concept or increase duration to include it.`,
      );
    } else {
      bounded.push(shot);
      duration += seconds;
    }
  }
  return {shots: bounded, duration, gaps};
}
