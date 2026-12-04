const $ = (id) => document.getElementById(id);
export function discoveryQuery(scope) {
  const params = new URLSearchParams({
    includeArchive: String($('includeArchive').checked),
    sort: $('discoverySort').value,
    dateField: $('discoveryDate').value,
    storage: $('discoveryStorage').value,
    folder: $('discoveryFolder').value,
  });
  for (const [key, id] of [
    ['after', 'discoveryAfter'],
    ['before', 'discoveryBefore'],
  ])
    if ($(id).value) params.set(key, new Date($(id).value).toISOString());
  if (scope === 'review' && params.get('sort') === 'modified') params.delete('sort');
  return params.toString();
}

export function resetDiscovery() {
  $('includeArchive').checked = false;
  $('discoverySort').value = 'modified';
  $('discoveryDate').value = 'modified';
  for (const id of ['discoveryAfter', 'discoveryBefore', 'discoveryStorage', 'discoveryFolder'])
    $(id).value = '';
}
