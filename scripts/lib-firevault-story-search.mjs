import {querySchema} from './lib-firevault-story-schema.mjs';
import {createHash} from 'node:crypto';
import {rankEvidence} from './lib-firevault-transcript-search.mjs';
export const momentKey = (row) =>
  createHash('sha256')
    .update(JSON.stringify([row.assetId, row.identity, row.start, row.end]))
    .digest('hex');
export function diverseMoments(rows, limit = 24) {
  const chosen = [],
    seen = new Set();
  for (const row of rows) {
    const text = row.summary?.toLowerCase().replace(/\W+/g, ' ').trim();
    if (!row.available || row.stale || (text && seen.has(text))) continue;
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
export async function semanticCandidates(prompt, moments, reviews, catalog, complete) {
  if (typeof prompt !== 'string' || prompt.trim().length < 3 || prompt.length > 500)
    throw new Error('Describe a concept in 3–500 characters');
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
  const eligible = reviewedEvidence(all.items, reviews, catalog);
  const results = [prompt, ...expanded.queries].flatMap((q) => rankEvidence(eligible, q));
  results.sort(
    (a, b) =>
      Number(b.shortlisted) - Number(a.shortlisted) || b.relevance.score - a.relevance.score,
  );
  const quoted = [...prompt.matchAll(/"([^"\n]+)"/g)].map((m) => m[0]).join(' ');
  const candidates = diverseMoments(quoted ? rankEvidence(results, quoted) : results);
  return {
    prompt,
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
    value.gaps.some((g) => typeof g !== 'string' || g.length > 500)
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
  if (diverseMoments(shots).length !== shots.length) throw new Error('Story repeats footage');
  const duration = shots.reduce((sum, s) => sum + s.end - s.start, 0);
  if (duration > targetSeconds || shots.some((s) => s.end - s.start > 120))
    throw new Error('Story exceeds duration budget; choose fewer complete passages');
  return {shots, duration, gaps: value.gaps};
}
