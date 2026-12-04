// Additive discovery contract shared by HTTP and MCP during the Rust migration.
export const discoveryFields = ['sort', 'dateField', 'after', 'before', 'storage', 'folder'];
const sorts = ['modified', 'ingested', 'oldest', 'name'];
const dates = ['modified', 'ingested', 'recorded'];
export function discoveryOptions(params) {
  const options = Object.fromEntries(discoveryFields.map((key) => [key, params.get(key) || '']));
  options.sort ||= 'modified';
  options.dateField ||= 'modified';
  if (!sorts.includes(options.sort) || !dates.includes(options.dateField))
    throw new Error('Invalid discovery sort or date field.');
  for (const key of ['after', 'before']) {
    if (!options[key]) continue;
    if (
      !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d{3})?)?(?:Z|[+-]\d{2}:\d{2})$/.test(
        options[key],
      ) ||
      !Number.isFinite(Date.parse(options[key]))
    )
      throw new Error('Date filters require an ISO timestamp with a timezone.');
  }
  if (options.after && options.before && Date.parse(options.after) > Date.parse(options.before))
    throw new Error('Start must be before end.');
  if (options.storage.length > 200 || options.folder.length > 300)
    throw new Error('Discovery filter is too long.');
  return options;
}
const timestamp = (item, field) =>
  field === 'recorded' ? Date.parse(item.recordedAt) :
    field === 'ingested' ? Date.parse(item.ingestedAt) : item.modified;
export function discoverFootage(items, options) {
  const after = options.after ? Date.parse(options.after) : -Infinity;
  const before = options.before ? Date.parse(options.before) : Infinity;
  const storageLocations = [...new Set(items.map((item) => item.location).filter(Boolean))].sort();
  const matches = items.filter((item) => {
    if (options.storage && item.location !== options.storage) return false;
    if (options.folder && !(item.folder || '').toLowerCase().includes(options.folder.toLowerCase()))
      return false;
    if (!options.after && !options.before) return true;
    const time = timestamp(item, options.dateField);
    return Number.isFinite(time) && time >= after && time <= before;
  });
  matches.sort((a, b) => {
    if (options.sort === 'name') return a.name.localeCompare(b.name) || a.id.localeCompare(b.id);
    const field = options.sort === 'ingested' ? 'ingested' : 'modified';
    const left = timestamp(a, field),
      right = timestamp(b, field);
    if (!Number.isFinite(left) || !Number.isFinite(right))
      return Number.isFinite(left) ? -1 : Number.isFinite(right) ? 1 : a.id.localeCompare(b.id);
    return (options.sort === 'oldest' ? left - right : right - left) || a.id.localeCompare(b.id);
  });
  return {
    items: matches,
    storageLocations,
    missingImportDates: items.filter((item) => !Number.isFinite(Date.parse(item.ingestedAt)))
      .length,
  };
}
