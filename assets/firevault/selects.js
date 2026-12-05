import {footageName} from './media-names.js';
import {openMomentEditor} from './moment-editor.js';
const el = (tag, text) => {
  const n = document.createElement(tag);
  n.textContent = text;
  return n;
};
const status = document.getElementById('status');
let token = '',
  categories = [],
  offset = 0,
  busy = false;
async function request(url, input) {
  const r = await fetch(url, {
    method: input ? 'POST' : 'GET',
    headers: input ? {'Content-Type': 'application/json', 'X-FireVault-Token': token} : {},
    body: input ? JSON.stringify(input) : undefined,
  });
  const d = await r.json();
  if (!r.ok || !d.ok) throw new Error(d.error || 'Request failed');
  return d;
}
function correct(row) {
  const dialog = el('dialog', ''),
    form = el('form', '');
  dialog.setAttribute('aria-label', 'Correct editing uses');
  form.append(el('h2', 'How should this moment be used?'));
  const fields = categories.map((category) => {
    const label = el('label', category),
      box = document.createElement('input');
    box.type = 'checkbox';
    box.value = category;
    box.checked = row.editing.categories.includes(category);
    label.prepend(box);
    form.append(label);
    return box;
  });
  const preference = document.createElement('select');
  preference.setAttribute('aria-label', 'Selection preference');
  for (const value of ['neutral', 'preferred', 'avoid']) {
    const o = el('option', value);
    o.value = value;
    preference.append(o);
  }
  preference.value = row.editing.preference;
  form.append(preference);
  const notes = document.createElement('textarea');
  notes.setAttribute('aria-label', 'Why or what should change?');
  notes.maxLength = 1000;
  notes.value = row.editing.notes;
  form.append(notes);
  const result = el('p', '');
  result.setAttribute('role', 'status');
  const save = el('button', 'Save correction'),
    cancel = el('button', 'Cancel');
  cancel.type = 'button';
  cancel.onclick = () => dialog.close();
  form.append(save, cancel, result);
  form.onsubmit = async (event) => {
    event.preventDefault();
    save.disabled = true;
    try {
      await request('/api/selects', {
        id: row.purposeId,
        revision: row.editing.revision,
        categories: fields.filter((b) => b.checked).map((b) => b.value),
        preference: preference.value,
        notes: notes.value,
      });
      dialog.close();
      await load();
    } catch (e) {
      result.textContent = e.message;
    } finally {
      save.disabled = false;
    }
  };
  dialog.append(form);
  dialog.onclose = () => dialog.remove();
  document.body.append(dialog);
  dialog.showModal();
}
async function markRange(row) {
  try {
    const {jobs} = await request('/api/frame-jobs');
    const job = jobs.find(
      (j) =>
        j.assetId === row.assetId &&
        j.identity === row.identity &&
        j.status === 'ready' &&
        j.report?.duration,
    );
    if (!job)
      throw new Error(
        'Source duration is not indexed yet; wait for ingestion or use the source editor.',
      );
    openMomentEditor(job, {seconds: row.start}, () => load(), {
      start: row.start,
      end: Math.min(job.report.duration, Math.max(row.end, row.start + 4)),
      summary: row.summary,
      tags: row.editing.categories,
    });
  } catch (error) {
    status.textContent = error.message;
  }
}
function card(row) {
  const n = el('article', '');
  n.append(el('h2', `${footageName(row.assetName)} · ${row.start.toFixed(2)}–${row.end.toFixed(2)}s`));
  const original = el('details', '');
  original.append(el('summary', 'Original filename'), el('p', row.assetName));
  n.append(original);
  if (row.preview) {
    const img = document.createElement('img');
    img.src = row.preview;
    img.alt = 'Source sample';
    img.width = 320;
    img.height = 180;
    img.loading = 'lazy';
    n.append(img);
  }
  n.append(
    el('p', row.summary),
    el(
      'p',
      `${row.editing.categories.join(', ') || 'Not yet classified'} · ${row.editing.confirmed ? 'Editor-corrected' : 'Suggestion'} · ${row.editing.preference}`,
    ),
  );
  if (row.editing.error) n.append(el('p', 'Classification issue: ' + row.editing.error));
  for (const label of row.editing.labels) {
    const detail = el('details', '');
    detail.append(el('summary', label.category + ' — evidence'), el('p', label.reason));
    for (const evidence of label.evidence)
      detail.append(el('p', `${evidence.kind}: ${evidence.text}`));
    n.append(detail);
  }
  n.append(
    el('p', row.editing.warning),
    el(
      'p',
      row.editing.quality.screened
        ? `Sampled quality flags: ${row.editing.quality.flags.join(', ') || 'none flagged; inspect full clip'}`
        : 'Technical quality not screened yet',
    ),
  );
  if (row.editing.notes) n.append(el('p', 'Editor: ' + row.editing.notes));
  const view = el('a', 'Watch source with context');
  view.href = `/media/${row.assetId}#t=${Math.max(0, row.start - 3)}`;
  const edit = el('button', 'Correct uses / prefer / avoid');
  edit.onclick = () => correct(row);
  const range = el('button', 'Review usable clip range');
  range.onclick = () => markRange(row);
  n.append(view, edit, range);
  return n;
}
async function load(more = false) {
  if (busy) return;
  busy = true;
  status.textContent = 'Finding source-backed candidates…';
  try {
    if (!more) offset = 0;
    const params = new URLSearchParams({
      category: document.getElementById('category').value,
      q: document.getElementById('query').value,
      offset: String(offset),
      includeAvoided: String(document.getElementById('avoided').checked),
    });
    const d = await request('/api/selects?' + params);
    token = d.token;
    categories = d.categories;
    const c = d.classification;
    status.textContent = `${d.total} distinct candidates · ${c.classified}/${c.current} moments classified · ${c.pending} pending · ${c.failed} failed · ${c.corrected} corrected. ${c.message}`;
    document.getElementById('coverage').textContent =
      `${d.coverage.fullyTranscribedAssets} fully transcribed sources of ${d.coverage.eligibleAssets} catalog assets. Unindexed footage may still contain what you need.`;
    document.getElementById('ranking').textContent = d.ranking;
    const results = document.getElementById('results');
    if (!more) results.replaceChildren();
    for (const row of d.items) results.append(card(row));
    if (!d.items.length && !more)
      results.append(
        el(
          'p',
          'No indexed candidates for these filters yet. Broaden the search or correct an existing moment.',
        ),
      );
    offset += d.items.length;
    document.getElementById('more').hidden = offset >= d.total;
  } catch (e) {
    status.textContent = e.message;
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
