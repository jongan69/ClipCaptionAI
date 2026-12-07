import {footageName} from './media-names.js';
import {editContext} from './context-editor.js';
const $ = (id) => document.getElementById(id);
const node = (tag, text = '', className = '') => {
  const n = document.createElement(tag);
  n.textContent = text;
  n.className = className;
  return n;
};
let offset = 0,
  controller = null,
  sequence = 0,
  loading = false,
  timer;
function card(row, token) {
  const card = node('article');
  const preview = row.moments.find((m) => m.preview)?.preview;
  if (preview) {
    const img = document.createElement('img');
    img.src = preview;
    img.alt = 'Frame from this source';
    img.loading = 'lazy';
    img.width = 320;
    img.height = 180;
    card.append(img);
  }
  const collection = [row.context.episode, row.context.event].filter(Boolean).join(' · ');
  if (collection) card.append(node('p', collection, 'collection'));
  card.append(
    node('h2', footageName(row.assetName)),
    node(
      'p',
      `${row.available ? 'Available' : 'Drive offline'} · ${row.evidenceCount ? row.evidenceCount + ' indexed moments' : 'Content indexing pending'}`,
    ),
  );
  if (row.context.stale) card.append(node('p', 'Source changed. Recheck its labels.', 'issue'));
  if (row.context.status === 'open') card.append(node('p', row.context.correction, 'issue'));
  const actions = node('div', '', 'actions');
  if (row.media) {
    const a = node('a', 'Watch source');
    a.href = row.media;
    const download = node('a', 'Download original');
    download.href = row.media;
    download.download = row.assetName;
    actions.append(a, download);
  }
  const edit = node('button', 'Labels & corrections');
  edit.disabled = !row.available;
  edit.onclick = () => editContext(row.context, token, () => load());
  actions.append(edit);
  card.append(actions);
  if (row.moments.length) {
    const scenes = node('details');
    scenes.append(node('summary', 'Explore matching moments'));
    for (const moment of row.moments) {
      scenes.append(node('p', moment.summary));
      if (moment.media) {
        const a = node('a', `${moment.start.toFixed(1)}–${moment.end.toFixed(1)}s · Watch moment`);
        a.href = moment.media;
        scenes.append(a);
      }
    }
    card.append(scenes);
  }
  const source = node('details', '', 'source-details');
  source.append(
    node('summary', 'Original file & source details'),
    node('p', row.assetName),
    node('p', row.folder),
    node('p', 'Source ID: ' + row.assetId),
    node('p', row.context.provenance),
  );
  if (row.context.status === 'resolved')
    source.append(node('p', 'Resolved: ' + row.context.correction));
  card.append(source);
  return card;
}
async function load(more = false) {
  if (more && loading) return;
  controller?.abort();
  controller = new AbortController();
  const requestId = ++sequence;
  loading = true;
  $('more').disabled = true;
  $('results').setAttribute('aria-busy', 'true');
  $('status').textContent = more ? 'Loading more footage…' : 'Finding footage…';
  try {
    if (!more) offset = 0;
    const params = new URLSearchParams({
      q: $('query').value.trim(),
      corrections: $('corrections').value,
      offset: String(offset),
    });
    const savedParams = new URLSearchParams(params);
    savedParams.delete('offset');
    history.replaceState(null, '', '/search.html?' + savedParams);
    const response = await fetch('/api/footage-search?' + params, {signal: controller.signal});
    const data = await response.json();
    if (!response.ok || !data.ok) throw new Error(data.error || 'Search failed');
    if (requestId !== sequence) return;
    $('status').textContent =
      `${data.total.toLocaleString()} sources found · ${data.corrections.open} need correction`;
    $('coverage').textContent =
      `${data.coverage.activeLibraryAssets.toLocaleString()} active library files. ${data.coverage.fullyTranscribedAssets} fully transcribed sources across the catalog. File discovery and content indexing are separate steps.`;
    $('warning').textContent = data.warning;
    if (!more) $('results').replaceChildren();
    for (const row of data.items) $('results').append(card(row, data.token));
    if (!data.items.length && !more)
      $('results').append(
        node(
          'p',
          'No known matches yet. Try an event or college name, or clear the filters. Unindexed footage may still contain this moment.',
          'empty',
        ),
      );
    offset += data.items.length;
    $('more').hidden = offset >= data.total;
  } catch (error) {
    if (requestId === sequence && error.name !== 'AbortError')
      $('status').textContent = `${error.message}. Press Search to retry.`;
  } finally {
    if (requestId === sequence) {
      loading = false;
      $('more').disabled = false;
      $('results').setAttribute('aria-busy', 'false');
    }
  }
}
const params = new URLSearchParams(location.search);
$('query').value = (params.get('q') || '').slice(0, 500);
if (['all', 'open', 'resolved', 'stale'].includes(params.get('corrections')))
  $('corrections').value = params.get('corrections');
$('filters').onsubmit = (e) => {
  e.preventDefault();
  clearTimeout(timer);
  void load();
};
$('query').oninput = () => {
  clearTimeout(timer);
  timer = setTimeout(() => void load(), 300);
};
$('corrections').onchange = () => {
  clearTimeout(timer);
  void load();
};
for (const chip of document.querySelectorAll('[data-query]'))
  chip.onclick = () => {
    clearTimeout(timer);
    $('query').value = chip.dataset.query;
    $('corrections').value = 'all';
    void load();
  };
$('clear').onclick = () => {
  clearTimeout(timer);
  $('query').value = '';
  $('corrections').value = 'all';
  void load();
};
$('more').onclick = () => load(true);
void load();
