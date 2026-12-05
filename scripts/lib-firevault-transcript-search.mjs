// Grounded retrieval: relevance scores are lexical evidence, never identity/semantic proof.
const stop = new Set(
  'a an and are as at be by can clip clips could do doing find footage for from get give happening he her him his i in is it just me my of on or please requested scene she show some talking that the their them there these they this to use video videos want was we were what when where which who with would you about moment moments'.split(
    ' ',
  ),
);
const aliases = new Map(
  Object.entries({
    lost: 'lose',
    losing: 'lose',
    losts: 'lose',
    dancing: 'dance',
    danced: 'dance',
    laughing: 'laugh',
    laughed: 'laugh',
    joking: 'joke',
    joked: 'joke',
    driving: 'drive',
    drove: 'drive',
  }),
);
function normalized(text, phrases = {}) {
  let value = text.toLowerCase();
  for (const [phrase, replacement] of Object.entries(phrases).sort(
    (a, b) => b[0].length - a[0].length,
  )) {
    const escaped = phrase.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    value = value.replace(new RegExp(`\\b${escaped}\\b`, 'gi'), () => replacement.toLowerCase());
  }
  return value
    .replace(/\btexas\s+a(?:&|\s+and\s+)m\b/g, 'texasam')
    .replace(/\btexas\s+state(?:\s+university)?\b/g, 'texasstate')
    .replace(/\btexas\s+tech(?:\s+university)?\b/g, 'texastech')
    .replace(/\bflorida state(?: university)?\b/g, 'fsu')
    .replace(/\blouisiana state(?: university)?\b/g, 'lsu')
    .replace(/\buniversity of central florida\b/g, 'ucf')
    .replace(/\buniversity of florida\b/g, 'uf')
    .replace(/\buniversity of georgia\b/g, 'uga')
    .replace(/\buniversity of tampa\b/g, 'utampa')
    .replace(/\bbama\b/g, 'alabama');
}
export function promptTerms(query, phrases = {}) {
  if (typeof query !== 'string' || query.length > 500)
    throw new Error('Use a prompt of at most 500 characters.');
  return [
    ...new Set(
      (normalized(query, phrases).match(/[\p{L}\p{N}]+/gu) ?? [])
        .filter((t) => !stop.has(t))
        .map((t) => aliases.get(t) ?? t),
    ),
  ].slice(0, 40);
}
export function rankEvidence(rows, query, phrases = {}) {
  const terms = promptTerms(query, phrases);
  const quotes = [...query.matchAll(/"([^"\n]+)"/g)].map((m) => m[1].toLowerCase());
  const ranked = rows.flatMap((row) => {
    const text = [
      row.summary,
      row.contextText,
      ...(row.tags ?? []),
      ...(row.people ?? []),
      row.location,
      row.assetName,
      row.folder,
      row.sourceContext?.episode,
      row.sourceContext?.event,
      ...(row.sourceContext?.people ?? []),
      ...(row.sourceContext?.tags ?? []),
      row.sourceContext?.notes,
    ]
      .filter(Boolean)
      .join(' ');
    const words = new Set(promptTerms(text.slice(0, 500), phrases));
    // Longer transcript context must not be truncated by the prompt input limit.
    for (const word of normalized(text, phrases).match(/[\p{L}\p{N}]+/gu) ?? [])
      words.add(aliases.get(word) ?? word);
    const matched = terms.filter((term) => words.has(term));
    if (quotes.some((quote) => !text.toLowerCase().includes(quote))) return [];
    if (terms.length && matched.length < Math.max(1, Math.ceil(terms.length * 0.5))) return [];
    const score = terms.length ? matched.length / terms.length : 0;
    return [
      {
        ...row,
        relevance: {
          score,
          matchedTerms: matched,
          unmatchedTerms: terms.filter((t) => !words.has(t)),
          method: 'contextual lexical evidence; not semantic or identity confirmation',
        },
      },
    ];
  });
  return ranked.sort(
    (a, b) =>
      b.relevance.score - a.relevance.score ||
      Number(b.confirmed) - Number(a.confirmed) ||
      a.start - b.start,
  );
}
export function transcriptPassages(segments, duration) {
  const valid = segments
    .filter(
      (s) =>
        Number.isFinite(s.start) &&
        Number.isFinite(s.end) &&
        s.start >= 0 &&
        s.end > s.start &&
        s.end <= duration &&
        typeof s.text === 'string' &&
        s.text.trim(),
    )
    .sort((a, b) => a.start - b.start);
  const passages = [];
  let current = null;
  for (const segment of valid) {
    if (!current || segment.start - current.end > 3 || segment.end - current.start > 25) {
      current = {
        start: segment.start,
        end: segment.end,
        summary: segment.text.trim(),
        segments: [segment],
      };
      passages.push(current);
    } else {
      current.end = Math.max(current.end, segment.end);
      current.summary += ' ' + segment.text.trim();
      current.segments.push(segment);
    }
  }
  return passages.map((p) => ({
    ...p,
    contextStart: Math.max(0, p.start - 5),
    contextEnd: Math.min(duration, p.end + 5),
    contextText: valid
      .filter((s) => s.end >= Math.max(0, p.start - 5) && s.start <= Math.min(duration, p.end + 5))
      .map((s) => s.text)
      .join(' '),
  }));
}
