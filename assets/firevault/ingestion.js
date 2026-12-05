import {footageName} from './media-names.js';
const $ = (id) => document.getElementById(id);
let offset = 0,
  rows = [],
  token = '',
  total = 0;
const selected = new Set();
const fields = ['shoot', 'location', 'participants', 'recordedAt', 'cameraProfile', 'evidence'];
async function api(url, options) {
  const response = await fetch(url, options),
    data = await response.json();
  if (!response.ok || !data.ok) throw new Error(data.error || 'Request failed.');
  return data;
}
function card(row) {
  const article = document.createElement('article');
  article.className = 'card';
  const label = document.createElement('label'),
    checkbox = document.createElement('input');
  checkbox.type = 'checkbox';
  checkbox.disabled = row.offline;
  checkbox.addEventListener('change', () =>
    checkbox.checked ? selected.add(row.id) : selected.delete(row.id),
  );
  label.append(checkbox, document.createTextNode(footageName(row.name)));
  const state = document.createElement('p');
  state.textContent = `${row.offline ? 'Offline · ' : ''}${row.stale ? 'Source changed · ' : ''}${Object.values(row.progress).join(' · ')}`;
  const details = document.createElement('p');
  details.textContent = row.record
    ? `${row.record.shoot} · ${row.record.location} · Shoot roster: ${row.record.participants.join(', ')}`
    : 'Shoot details needed';
  const source = document.createElement('p');
  const proof = row.sourceEvidence;
  source.textContent = !proof
    ? 'Source/profile audit pending.'
    : proof.stale
      ? 'Source/profile evidence is stale; re-audit required.'
      : `${proof.sourceHint} · Reported profile: ${proof.reportedProfile} · Encoding: ${proof.encoding ?? proof.signal}${proof.dolbyVision ? ' · Dolby Vision' : ''} · ${proof.status}. ${proof.handling}`;
  const video = document.createElement('video');
  const acquisition = document.createElement('p');
  acquisition.textContent =
    proof && !proof.stale && proof.acquisition && proof.acquisitionAudit?.status === 'complete'
      ? Object.entries(proof.acquisition)
          .map(
            ([field, detail]) =>
              `${field}: ${detail.status === 'recorded' ? detail.readings[0].value : detail.status}`,
          )
          .join(' · ') + ' · File-level metadata; settings may vary during recording.'
      : proof?.acquisitionAudit?.status === 'error'
        ? 'Lens and exposure audit failed; recheck the original file.'
        : 'Lens and exposure metadata pending.';
  video.controls = true;
  video.preload = 'none';
  video.playsInline = true;
  if (!row.offline) video.src = `/media/${row.id}`;
  const load = document.createElement('button');
  load.type = 'button';
  load.textContent = 'Load details';
  load.disabled = !row.record;
  load.addEventListener('click', () => {
    for (const field of fields)
      $(field).value =
        field === 'participants' ? row.record.participants.join(', ') : (row.record[field] ?? '');
  });
  article.append(label, state, details, source, acquisition, video, load);
  return article;
}
async function refresh() {
  $('status').textContent = 'Loading footage…';
  $('save').disabled = true;
  selected.clear();
  try {
    const data = await api(
      `/api/ingestion?q=${encodeURIComponent($('query').value)}&offset=${offset}&source=${encodeURIComponent($('source').value)}`,
    );
    rows = data.items;
    token = data.token;
    total = data.total;
    const source = $('source').value;
    $('source').replaceChildren(
      ...['', ...(data.sources ?? [])].map((name) => {
        const option = document.createElement('option');
        option.value = name;
        option.textContent = name || 'All sources';
        return option;
      }),
    );
    $('source').value = source;
    $('items').replaceChildren(...rows.map(card));
    $('status').textContent = total
      ? `${offset + 1}–${Math.min(offset + rows.length, total)} of ${total} clips`
      : 'No matching footage. Try a filename or broader shoot name.';
    $('previous').disabled = offset === 0;
    $('next').disabled = offset + rows.length >= total;
    $('save').disabled = false;
  } catch (error) {
    rows = [];
    $('items').replaceChildren();
    $('status').textContent = `Could not load: ${error.message}. Search again to retry.`;
  }
}
$('search').addEventListener('submit', (event) => {
  event.preventDefault();
  offset = 0;
  void refresh();
});
$('previous').addEventListener('click', () => {
  offset = Math.max(0, offset - 24);
  void refresh();
});
$('next').addEventListener('click', () => {
  offset += 24;
  void refresh();
});
$('select').addEventListener('click', () => {
  for (const input of $('items').querySelectorAll('input:not(:disabled)')) {
    input.checked = true;
    input.dispatchEvent(new Event('change'));
  }
});
$('metadata').addEventListener('submit', async (event) => {
  event.preventDefault();
  if (!selected.size) {
    $('result').textContent = 'Select at least one clip.';
    return;
  }
  const records = rows
    .filter((row) => selected.has(row.id))
    .map((row) => ({
      assetId: row.id,
      identity: row.identity,
      revision: row.record?.revision ?? 0,
      shoot: $('shoot').value.trim(),
      location: $('location').value.trim(),
      recordedAt: $('recordedAt').value.trim() || null,
      participants: [
        ...new Set(
          $('participants')
            .value.split(',')
            .map((v) => v.trim())
            .filter(Boolean),
        ),
      ],
      cameraProfile: $('cameraProfile').value,
      evidence: $('evidence').value.trim(),
    }));
  $('save').disabled = true;
  $('result').textContent = 'Saving…';
  try {
    const data = await api('/api/ingestion', {
      method: 'POST',
      headers: {'Content-Type': 'application/json', 'X-FireVault-Token': token},
      body: JSON.stringify({records}),
    });
    $('result').textContent =
      `Saved ${data.updated} clips. Originals unchanged; color transforms not applied.`;
    await refresh();
  } catch (error) {
    $('result').textContent = `Not saved: ${error.message}`;
    $('save').disabled = false;
  }
});
void refresh();
