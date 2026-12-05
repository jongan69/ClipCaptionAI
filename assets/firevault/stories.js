const el = (tag, value) => {
  const n = document.createElement(tag);
  n.textContent = value;
  return n;
};
let token = '',
  working = false;
const status = document.getElementById('status');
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
async function action(task) {
  if (working) return;
  working = true;
  status.textContent =
    'Working locally… this can take up to four minutes. No upload or publishing.';
  try {
    await task();
    status.textContent = 'Saved.';
    await refresh();
  } catch (e) {
    status.textContent = e.message;
  } finally {
    working = false;
  }
}
function shotCard(shot) {
  const n = el('li', '');
  n.append(
    el('strong', `${shot.role}: ${shot.start.toFixed(2)}–${shot.end.toFixed(2)}s`),
    el('p', shot.summary),
    el('p', shot.reason),
  );
  const a = el('a', 'Watch original evidence');
  a.href = shot.media;
  n.append(a);
  if (shot.editorNotes) n.append(el('p', `Editor feedback: ${shot.editorNotes}`));
  const feedback = el('button', 'Exclude source / request changes');
  feedback.type = 'button';
  feedback.onclick = () =>
    action(async () => {
      const notes = window.prompt(
        'What needs correcting? This excludes the source from future story selection until reviewed again.',
      );
      if (!notes?.trim()) return;
      const {asset} = await request('/api/assets/' + shot.assetId);
      await request('/api/review', {
        id: asset.id,
        identity: asset.identity,
        revision: asset.review.revision,
        role: asset.review.role,
        decision: 'changes-requested',
        notes,
      });
    });
  n.append(feedback);
  return n;
}
function planCard(row) {
  const card = el('article', '');
  card.append(
    el('h2', row.prompt),
    el('p', `${row.status} · ${Math.round(row.percent)}% · ${row.duration.toFixed(1)} seconds`),
  );
  card.append(el('p', row.warning));
  for (const gap of row.gaps) card.append(el('p', 'Missing / verify: ' + gap));
  for (const warning of row.qualityWarnings ?? [])
    card.append(el('p', 'Quality review: ' + warning));
  if (row.error) card.append(el('p', row.error));
  const list = el('ol', '');
  const keys = row.shots.map((s) => s.key);
  row.shots.forEach((shot) => {
    const li = shotCard(shot);
    if (row.status === 'draft') {
      const remove = el('button', 'Remove shot');
      remove.onclick = () => {
        keys.splice(keys.indexOf(shot.key), 1);
        li.remove();
      };
      const up = el('button', 'Move earlier');
      up.onclick = () => {
        const i = keys.indexOf(shot.key);
        if (i > 0) {
          [keys[i - 1], keys[i]] = [keys[i], keys[i - 1]];
          list.insertBefore(li, li.previousElementSibling);
        }
      };
      li.append(up, remove);
    }
    list.append(li);
  });
  card.append(list);
  if (row.status === 'draft' && row.shots.length) {
    const save = el('button', 'Save revised shot order');
    save.onclick = () => action(() => request('/api/stories/revise', {id: row.id, keys}));
    const render = el('button', 'Render reviewed plan');
    render.onclick = () =>
      action(async () => {
        if (JSON.stringify(keys) !== JSON.stringify(row.shots.map((s) => s.key)))
          throw new Error('Save your revised shot order, then render the new draft.');
        const acknowledged =
          !row.gaps.length || window.confirm('Render with the listed gaps still unfilled?');
        if (!acknowledged) return;
        await request('/api/stories/render', {id: row.id, acknowledgeGaps: acknowledged});
      });
    card.append(save, render);
  }
  if (row.media) {
    const v = document.createElement('video');
    v.controls = true;
    v.preload = 'metadata';
    v.src = row.media;
    v.width = 640;
    card.append(v);
    const a = el('a', 'Download review edit');
    a.href = row.media;
    a.download = 'story-review.mp4';
    card.append(a);
  }
  return card;
}
async function refresh() {
  const d = await request('/api/stories');
  token = d.token;
  if (d.metrics)
    document.getElementById('metrics').textContent =
      `${d.metrics.plans} plans · ${d.metrics.readyExports} review exports · ${d.metrics.noMatchPlans} without matches · ${d.metrics.manuallyRevisedPlans} manually revised`;
  document.getElementById('plans').replaceChildren(...d.stories.slice(0, 30).map(planCard));
  const c = await request('/api/coverage');
  document.getElementById('coverage').textContent =
    `${c.complete} fully transcribed · ${c.partial} partial · ${c.unprocessed} unprocessed · ${c.offline} offline · ${c.failed} failed. Missing search results do not prove missing footage.`;
}
document.getElementById('concept').onsubmit = (e) => {
  e.preventDefault();
  void action(() =>
    request('/api/stories/plan', {
      prompt: document.getElementById('prompt').value,
      targetSeconds: Number(document.getElementById('duration').value),
      purpose: document.getElementById('purpose').value,
    }),
  );
};
void refresh().catch((e) => {
  status.textContent = e.message;
});

document.getElementById('refresh').onclick = () => action(refresh);
