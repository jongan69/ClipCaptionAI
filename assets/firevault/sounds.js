import {footageName} from './media-names.js';
const $ = (id) => document.getElementById(id);
const element = (tag, value) => {
  const e = document.createElement(tag);
  e.textContent = value;
  return e;
};
let offset = 0,
  controller,
  sequence = 0;
function card(row) {
  const article = element('article', '');
  article.className = 'result-card';
  article.append(
    element('h2', footageName(row.assetName)),
    element('p', row.sound.categories.join(' · ')),
    element('p', row.summary),
    element('p', `${row.start.toFixed(2)}–${row.end.toFixed(2)} seconds · ${row.sound.basis}`),
  );
  if (row.sound.musicFlag)
    article.append(element('p', 'Possible music in this context — review rights before reuse.'));
  const play = element('button', 'Listen in source');
  play.type = 'button';
  play.onclick = () => {
    const video = document.createElement('video');
    video.controls = true;
    video.preload = 'metadata';
    video.src = row.media;
    video.setAttribute('aria-label', 'Source sound preview');
    video.addEventListener(
      'loadedmetadata',
      () => {
        video.currentTime = row.start;
      },
      {once: true},
    );
    video.addEventListener('timeupdate', () => {
      if (video.currentTime >= row.end) video.pause();
    });
    video.addEventListener(
      'error',
      () => {
        article.append(element('p', 'Preview unavailable. Open the source or retry later.'));
      },
      {once: true},
    );
    play.replaceWith(video);
  };
  const source = element('a', 'Open surrounding source');
  source.href = `/media/${row.assetId}#t=${Math.max(0, row.start - 3)}`;
  source.target = '_blank';
  source.rel = 'noopener';
  const download = element('button', 'Download edit cue');
  download.type = 'button';
  download.onclick = () => {
    const url = URL.createObjectURL(
      new Blob([JSON.stringify(row.sound.cue, null, 2)], {type: 'application/json'}),
    );
    const link = element('a', '');
    link.href = url;
    link.download = `sound-${row.assetId}-${row.start}.json`;
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  };
  const correct = element('a', 'Review or correct moment labels');
  correct.href = '/moments.html';
  const actions = element('div', '');
  actions.className = 'actions';
  actions.append(play, source, download, correct);
  article.append(actions);
  return article;
}
async function load(more = false) {
  controller?.abort();
  controller = new AbortController();
  const current = ++sequence;
  if (!more) offset = 0;
  $('results').setAttribute('aria-busy', 'true');
  $('more').disabled = true;
  $('status').textContent = 'Finding sounds…';
  try {
    const params = new URLSearchParams({
      q: $('query').value,
      category: $('category').value,
      offset: String(offset),
    });
    const response = await fetch('/api/sounds?' + params, {signal: controller.signal});
    const data = await response.json();
    if (!response.ok || !data.ok) throw new Error(data.error || 'Sound search failed');
    if (current !== sequence) return;
    if (!more) $('results').replaceChildren();
    for (const row of data.items) $('results').append(card(row));
    offset += data.items.length;
    $('more').hidden = offset >= data.total;
    $('status').textContent = `${data.total} candidates · listen before reuse`;
    $('coverage').textContent =
      `${data.coverage.transcribedAssets} sources have transcript evidence. ${data.warning}`;
    if (!data.total)
      $('results').append(
        element(
          'p',
          'No indexed candidates match. Try another phrase or category; unprocessed footage may still contain it.',
        ),
      );
  } catch (error) {
    if (current === sequence && error.name !== 'AbortError')
      $('status').textContent = error.message + '. Press Search to retry.';
  } finally {
    if (current === sequence) {
      $('results').setAttribute('aria-busy', 'false');
      $('more').disabled = false;
    }
  }
}
$('filters').onsubmit = (event) => {
  event.preventDefault();
  void load();
};
$('category').onchange = () => void load();
$('more').onclick = () => void load(true);
void load();
