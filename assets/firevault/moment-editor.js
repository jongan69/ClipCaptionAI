const element = (tag, text) => {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
};
const splitLabels = (value) =>
  value
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);

export function openMomentEditor(job, frame, onSaved, seed = null) {
  const dialog = element('dialog');
  const form = element('form');
  const title = element('h2', 'Describe this source moment');
  title.id = 'momentEditorTitle';
  dialog.setAttribute('aria-labelledby', title.id);
  const intro = element(
    'p',
    'Watch the source first. Describe what is visible, and add people or location labels only when you know them. This does not approve a post.',
  );
  const source = element('a', 'Watch surrounding source');
  source.href = `/media/${job.assetId}#t=${Math.max(0, frame.seconds - 5)}`;
  source.target = '_blank';
  source.rel = 'noopener';
  const fields = {};
  for (const [key, label, type, value] of [
    ['start', 'Start (seconds)', 'number', String(seed?.start ?? frame.seconds)],
    [
      'end',
      'End (seconds)',
      'number',
      String(seed?.end ?? Math.min(job.report.duration, frame.seconds + 1)),
    ],
    ['summary', 'What happens in this moment?', 'textarea', seed?.summary ?? ''],
    ['tags', 'Actions / objects / themes (comma separated)', 'text', seed?.tags?.join(', ') ?? ''],
    ['people', 'Known people (comma separated; optional)', 'text', ''],
    ['location', 'Known location (optional)', 'text', ''],
  ]) {
    const wrapper = element('label', label);
    const input = element(type === 'textarea' ? 'textarea' : 'input');
    if (type !== 'textarea') input.type = type;
    input.value = value;
    input.name = key;
    input.required = ['start', 'end', 'summary'].includes(key);
    if (type === 'number') {
      input.min = '0';
      input.max = String(job.report.duration);
      input.step = 'any';
    } else input.maxLength = key === 'summary' ? 2000 : 500;
    wrapper.append(input);
    form.append(wrapper);
    fields[key] = input;
  }
  const roleLabel = element('label', 'Story role');
  const role = element('select');
  for (const value of [
    'unassigned',
    'setup',
    'action',
    'reaction',
    'payoff',
    'context',
    'transition',
    'dialogue',
  ]) {
    const option = element('option', value);
    option.value = value;
    role.append(option);
  }
  roleLabel.append(role);
  form.append(roleLabel);
  const confirmLabel = element('label', ' I reviewed the source and confirm this description');
  const confirmed = element('input');
  confirmed.type = 'checkbox';
  confirmLabel.prepend(confirmed);
  form.append(confirmLabel);
  const status = element('p');
  status.setAttribute('role', 'status');
  const save = element('button', 'Save scene note');
  save.type = 'submit';
  const cancel = element('button', 'Close');
  cancel.type = 'button';
  cancel.onclick = () => dialog.close();
  form.append(status, save, cancel);
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  const id = Array.from(bytes, (value) => value.toString(16).padStart(2, '0')).join('');
  let revision = 0;
  form.onsubmit = async (event) => {
    event.preventDefault();
    save.disabled = true;
    status.textContent = 'Saving…';
    try {
      const start = Number(fields.start.value),
        end = Number(fields.end.value);
      if (end <= start) throw new Error('End must be after start.');
      const session = await fetch('/api/library').then((response) => response.json());
      if (!session.ok || !session.token) throw new Error('Library session unavailable.');
      const response = await fetch('/api/moments', {
        method: 'POST',
        headers: {'Content-Type': 'application/json', 'x-firevault-token': session.token},
        body: JSON.stringify({
          id,
          revision,
          assetId: job.assetId,
          identity: job.identity,
          start,
          end,
          summary: fields.summary.value.trim(),
          tags: splitLabels(fields.tags.value),
          people: splitLabels(fields.people.value),
          location: fields.location.value.trim(),
          storyRole: role.value,
          evidenceKind: 'editor-observation',
          confirmed: confirmed.checked,
          evidenceReference: `/media/${job.assetId}#t=${start},${end}`,
        }),
      });
      const result = await response.json();
      if (!response.ok || !result.ok) throw new Error(result.error || 'Save failed.');
      revision = result.moment.revision;
      status.textContent = 'Saved. This moment is now searchable.';
      void onSaved();
    } catch (error) {
      status.textContent = error.message;
    } finally {
      save.disabled = false;
    }
  };
  dialog.append(title, intro, source, form);
  dialog.addEventListener('close', () => dialog.remove());
  document.body.append(dialog);
  dialog.showModal();
  fields.summary.focus();
}
