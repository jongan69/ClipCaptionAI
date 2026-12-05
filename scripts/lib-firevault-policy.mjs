// Browse policy only: never authorizes deletion or changes an asset's identity.
export const excludedDevice = (spec, policy = {}) =>
  policy.excludedRoots?.includes(spec.root) === true;
const supportFolders = new Set([
  'project',
  'catalog',
  'archive dependencies',
  'archive verification records',
  'assets',
  'audio',
  'proxy',
  'proxies',
  'cacheclip',
  'optimized media',
  'library records',
  'source trees',
  'related sources',
]);
const matches = (text, terms = []) =>
  terms.some((term) =>
    text.toLowerCase().replace(/[-_ ]/g, '').includes(term.toLowerCase().replace(/[-_ ]/g, '')),
  );
export function libraryExclusion(item, policy) {
  if (!policy) return null;
  if (policy.excludedIds?.includes(item.id)) return 'archived-by-owner-policy';
  if (matches(`${item.name || ''} ${item.sourceUrl || ''}`, policy.excludedTerms))
    return 'outside-team';
  const parts = (item.relative || item.folder || '').split('/');
  if (policy.archiveLocations?.includes(item.location)) return 'archive-drive';
  if (item.location === 'Mac app outputs') return 'working-outputs';
  if (policy.archiveFolders?.includes(parts[0])) return 'backup-or-cold-storage';
  if (parts.some((part) => supportFolders.has(part.toLowerCase()))) return 'editing-support';
  if (policy.excludedRelative?.includes(item.relative)) return 'archive-drive-import';
  if (/\b(?:proxy|nav-only|test-pattern|black-screen|salvage)\b/i.test(item.name))
    return 'working-derivative';
  if (
    item.source === 'vm' &&
    policy.teamTerms?.length &&
    !matches(`${item.sourceUrl || ''} ${item.folder || ''} ${item.name || ''}`, policy.teamTerms)
  )
    return 'outside-team-or-unidentified';
  const cutoff = Date.parse(policy.after);
  const recording = policy.recordingDates?.[item.relative];
  if (
    recording &&
    recording.bytes === item.bytes &&
    recording.modified === item.modified &&
    Number.isFinite(Date.parse(recording.recordedAt)) &&
    Date.parse(recording.recordedAt) < cutoff
  )
    return 'older-recording-date';
  // A newer filesystem date is not proof of a newer recording. Keep that distinction explicit.
  if (Number.isFinite(item.modified) && item.modified > 0 && item.modified < cutoff)
    return 'older-file-date';
  return null;
}
export function curateLibrary(items, policy, includeArchive = false) {
  const counts = {};
  const visible = items
    .map((item) => {
      const date = policy?.recordingDates?.[item.relative];
      return date && date.bytes === item.bytes && date.modified === item.modified
        ? {...item, recordedAt: date.recordedAt}
        : item;
    })
    .filter((item) => {
      const reason = libraryExclusion(item, policy);
      if (reason) counts[reason] = (counts[reason] || 0) + 1;
      return includeArchive || !reason;
    });
  return {items: visible, excluded: counts, after: policy?.after ?? null, includeArchive};
}
