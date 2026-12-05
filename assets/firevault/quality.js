import {footageName} from './media-names.js';
const $ = (id) => document.getElementById(id),
  names = ['brightness', 'contrast', 'saturation', 'gamma'];
let compared = '';
const signature = () =>
  JSON.stringify([
    active?.id,
    Number($('seconds').value),
    ...names.map((name) => Number($(name).value)),
  ]);
let token = '',
  offset = 0,
  active = null,
  request = 0;
async function api(url, input) {
  const response = await fetch(
    url,
    input
      ? {
          method: 'POST',
          headers: {'Content-Type': 'application/json', 'X-FireVault-Token': token},
          body: JSON.stringify(input),
        }
      : undefined,
  );
  const data = await response.json();
  if (!response.ok || !data.ok) throw new Error(data.error || 'Request failed');
  return data;
}
function correction() {
  return {
    ...Object.fromEntries(names.map((name) => [name, Number($(name).value)])),
    inputProfile: 'rec709',
    decision: $('decision').value,
    notes: $('notes').value.trim(),
  };
}
function reset() {
  for (const name of names) $(name).value = name === 'brightness' ? 0 : 1;
}
async function refresh() {
  try {
    const data = await api(
      `/api/quality?q=${encodeURIComponent($('query').value)}&offset=${offset}`,
    );
    token = data.token;
    const c = data.counts;
    $('progress').textContent =
      `${c.analyzed}/${c.total} screened · ${c.failed} failed · ${c.offline} offline · ${c.reviewed} accepted recipes. ${data.status.message}`;
    $('items').replaceChildren();
    for (const row of data.items) {
      const el = document.createElement('article'),
        heading = document.createElement('h3'),
        details = document.createElement('p'),
        button = document.createElement('button');
      heading.textContent = footageName(row.name);
      details.textContent =
        row.analysis?.status === 'ready'
          ? row.analysis.report.flags.join(' · ')
          : row.analysis?.error || 'Waiting for screening';
      button.textContent = 'Review and correct';
      button.disabled = row.offline || row.analysis?.status !== 'ready';
      button.addEventListener('click', () => void open(row));
      el.append(heading, details, button);
      $('items').append(el);
    }
    $('previous').disabled = offset === 0;
    $('next').disabled = offset + 24 >= data.total;
  } catch (error) {
    $('progress').textContent = `Could not load: ${error.message}. Search to retry.`;
  }
}
async function original() {
  compared = '';
  const key = ++request;
  $('before').hidden = true;
  $('before').removeAttribute('src');
  $('after').hidden = true;
  $('after').removeAttribute('src');
  $('result').textContent = 'Loading original frame…';
  try {
    const data = await api('/api/quality/preview', {
      assetId: active.id,
      identity: active.identity,
      seconds: Number($('seconds').value),
    });
    if (key !== request) return;
    $('before').src = data.url;
    $('before').hidden = false;
    $('result').textContent = 'Original frame ready.';
  } catch (error) {
    if (key === request) $('result').textContent = error.message;
  }
}
async function open(row) {
  active = row;
  reset();
  $('confirmed').checked = false;
  $('decision').value = 'draft';
  $('notes').value = '';
  if (row.review?.identity === row.identity) {
    const c = row.review.correction;
    for (const name of names) $(name).value = c[name];
    $('decision').value = c.decision;
    $('notes').value = c.notes;
  }
  $('name').textContent = footageName(row.name);
  const report = row.analysis.report;
  $('metadata').textContent =
    `${report.video.width}×${report.video.height} · Transfer: ${report.video.color_transfer || 'unspecified'} · ${report.coverage}`;
  const hdr = report.flags.includes('hdr-transform-required');
  $('preview').disabled = hdr;
  $('save').disabled = hdr;
  $('confirmed').disabled = hdr;
  $('video').src = `/media/${row.id}`;
  $('seconds').max = report.duration - 0.05;
  $('seconds').value = report.samples[0].seconds.toFixed(2);
  $('samples').replaceChildren();
  for (const sample of report.samples) {
    const button = document.createElement('button');
    button.textContent = `${sample.seconds.toFixed(1)}s · dark ${Math.round(sample.darkFraction * 100)}% · bright ${Math.round(sample.brightFraction * 100)}%`;
    button.addEventListener('click', () => {
      $('seconds').value = sample.seconds;
      $('video').currentTime = sample.seconds;
      void original();
    });
    $('samples').append(button);
  }
  $('editor').showModal();
  await original();
  if (hdr)
    $('result').textContent =
      'HDR footage: SDR correction is blocked until a verified normalization transform is available.';
}
$('controls').addEventListener('submit', async (event) => {
  event.preventDefault();
  if ($('decision').value === 'accepted' && compared !== signature()) {
    $('result').textContent = 'Compare the current correction before accepting it.';
    return;
  }
  $('save').disabled = true;
  try {
    const data = await api('/api/quality/review', {
      assetId: active.id,
      identity: active.identity,
      revision: active.review?.revision ?? 0,
      correction: correction(),
    });
    active.review = data.review;
    $('result').textContent =
      'Saved a new correction revision. Accepted recipes apply to new local review edits; originals and existing exports stay unchanged.';
  } catch (error) {
    $('result').textContent = error.message;
  } finally {
    $('save').disabled = false;
  }
});
$('preview').addEventListener('click', async () => {
  if (!$('controls').reportValidity()) return;
  const key = ++request;
  const expected = signature();
  $('preview').disabled = true;
  $('after').hidden = true;
  $('after').removeAttribute('src');
  $('result').textContent = 'Rendering adjusted frame…';
  try {
    const data = await api('/api/quality/preview', {
      assetId: active.id,
      identity: active.identity,
      seconds: Number($('seconds').value),
      correction: correction(),
    });
    if (key === request) {
      $('after').src = data.url;
      $('after').hidden = false;
      compared = expected;
      $('result').textContent =
        'Compare shadow detail, highlights and skin. This is one frame only.';
    }
  } catch (error) {
    if (key === request) $('result').textContent = error.message;
  } finally {
    $('preview').disabled = false;
  }
});
$('reset').addEventListener('click', () => {
  reset();
  $('after').hidden = true;
  $('after').removeAttribute('src');
});
$('seconds').addEventListener('change', () => void original());
$('close').addEventListener('click', () => {
  $('video').pause();
  request++;
  $('editor').close();
  void refresh();
});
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
void refresh();

for (const name of names)
  $(name).addEventListener('input', () => {
    compared = '';
    $('after').hidden = true;
    $('after').removeAttribute('src');
  });

setInterval(() => {
  if (!$('editor').open && !document.hidden) void refresh();
}, 15000);
