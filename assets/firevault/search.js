import {editContext} from './context-editor.js';
const node = (tag, text = '') => {
  const n = document.createElement(tag);
  n.textContent = text;
  return n;
};
let offset = 0,
  busy = false;
async function load(more = false) {
  if (busy) return;
  busy = true;
  const status = document.getElementById('status');
  status.textContent = 'Searching sources and indexed moments…';
  try {
    if (!more) offset = 0;
    const params = new URLSearchParams({
      q: document.getElementById('query').value,
      corrections: document.getElementById('corrections').value,
      offset,
    });
    const response = await fetch('/api/footage-search?' + params),
      data = await response.json();
    if (!response.ok || !data.ok) throw new Error(data.error || 'Search failed');
    status.textContent = `${data.total} matching sources · ${data.corrections.open} open corrections · ${data.corrections.stale} changed sources`;
    document.getElementById('coverage').textContent =
      `${data.coverage.activeLibraryAssets} active library files; ${data.coverage.assetsWithFrameSamples} catalog sources sampled, ${data.coverage.fullyTranscribedAssets} fully transcribed. Cataloging is not full content processing.`;
    document.getElementById('warning').textContent = data.warning;
    const results = document.getElementById('results');
    if (!more) results.replaceChildren();
    for (const row of data.items) {
      const card = node('article');
      card.append(
        node('h2', row.assetName),
        node('p', row.folder),
        node('p', [row.context.episode, row.context.event].filter(Boolean).join(' · ')),
        node('p', `${row.evidenceCount} indexed moments · ${row.context.provenance}`),
      );
      if (row.context.stale) card.append(node('p', 'Source changed. Previous labels need review.'));
      if (row.context.correction)
        card.append(node('p', `${row.context.status}: ${row.context.correction}`));
      if (row.media) {
        const link = node('a', 'Watch source');
        link.href = row.media;
        card.append(link);
      } else card.append(node('p', 'Drive offline; reconnect to play or correct.'));
      for (const moment of row.moments) {
        const detail = node('details');
        detail.append(
          node(
            'summary',
            `${moment.start.toFixed(1)}–${moment.end.toFixed(1)}s · ${moment.evidenceKind}`,
          ),
          node('p', moment.summary),
        );
        if (moment.media) {
          const a = node('a', 'Watch exact moment');
          a.href = moment.media;
          detail.append(a);
        }
        card.append(detail);
      }
      const edit = node('button', 'Edit labels / mark a correction');
      edit.disabled = !row.available;
      edit.onclick = () => editContext(row.context, data.token, () => load());
      card.append(edit);
      results.append(card);
    }
    if (!data.items.length && !more)
      results.append(
        node(
          'p',
          'No known match. Unindexed or unlabeled footage may still contain it; try an episode folder or add source context.',
        ),
      );
    offset += data.items.length;
    document.getElementById('more').hidden = offset >= data.total;
  } catch (error) {
    status.textContent = error.message;
  } finally {
    busy = false;
  }
}
document.getElementById('filters').onsubmit = (e) => {
  e.preventDefault();
  void load();
};
document.getElementById('more').onclick = () => load(true);
void load();
