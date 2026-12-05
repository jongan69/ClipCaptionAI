import {rankEvidence} from './lib-firevault-transcript-search.mjs';
const patterns = {
  reaction: /\b(laugh\w*|cheer\w*|scream\w*|gasp\w*|applause|clapping)\b/i,
  ambience: /\b(crowd|rain|wind|traffic|ocean|birds?|room tone|ambien\w*)\b/i,
  impact: /\b(slam\w*|crash\w*|bang|thud|clink\w*|knock\w*)\b/i,
  movement: /\b(footsteps?|engine|revving|swoosh|whoosh|skateboard)\b/i,
  music: /\b(music|song|singing|dj|concert|lyrics|beat|rave)\b/i,
};
export const soundCategories = ['all', 'dialogue', ...Object.keys(patterns)];
export function soundCandidates(rows, {query = '', category = 'all', offset = 0} = {}) {
  if (!soundCategories.includes(category) || !Number.isSafeInteger(offset) || offset < 0)
    throw new Error('Invalid sound-library filter');
  const seen = new Set();
  const candidates = rows.flatMap((row) => {
    if (
      !row.available ||
      row.stale ||
      !Number.isFinite(row.start) ||
      !Number.isFinite(row.end) ||
      row.start < 0 ||
      row.end <= row.start
    )
      return [];
    const text = [row.summary, ...(row.tags || [])].join(' ');
    const categories = Object.entries(patterns)
      .filter(([, p]) => p.test(text))
      .map(([key]) => key);
    if (row.evidenceKind === 'transcript') categories.unshift('dialogue');
    if (!categories.length || (category !== 'all' && !categories.includes(category))) return [];
    const key = `${row.assetId}:${row.identity}:${row.start}:${row.end}`;
    if (seen.has(key)) return [];
    seen.add(key);
    return [
      {
        ...row,
        sound: {
          categories,
          status: 'needs-listening-review',
          basis:
            row.evidenceKind === 'transcript'
              ? 'Machine transcript; sound and timing need listening review'
              : 'Scene annotation; audible sound is not confirmed',
          rights:
            'Unverified; source ownership does not clear background music or third-party audio',
          musicFlag: patterns.music.test([text, row.contextText].join(' ')),
          cue: {
            version: 1,
            assetId: row.assetId,
            identity: row.identity,
            start: row.start,
            end: row.end,
            media: row.media,
            description: row.summary,
            clearedForReuse: false,
          },
        },
      },
    ];
  });
  const ranked = rankEvidence(candidates, query);
  return {
    items: ranked.slice(offset, offset + 30),
    total: ranked.length,
    offset,
    warning:
      'Evidence-based candidates, not an acoustic scan. Missing results do not mean the sound is absent. Originals are unchanged.',
  };
}
