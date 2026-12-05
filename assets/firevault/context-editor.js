const node = (tag, text = '') => {
  const n = document.createElement(tag);
  n.textContent = text;
  return n;
};
export function editContext(context, token, saved) {
  const dialog = node('dialog'),
    form = node('form'),
    fields = {};
  dialog.setAttribute('aria-label', 'Source context and corrections');
  form.append(
    node('h2', 'Organize this source'),
    node(
      'p',
      'Labels describe the source or shoot, not who appears in every shot. Stale labels must be rechecked.',
    ),
  );
  for (const [key, title] of [
    ['episode', 'Episode / college'],
    ['event', 'Event'],
    ['people', 'Known people (comma separated)'],
    ['tags', 'Tags (comma separated)'],
    ['notes', 'Context notes'],
    ['correction', 'What needs correcting?'],
  ]) {
    const label = node('label', title),
      field = node(['notes', 'correction'].includes(key) ? 'textarea' : 'input');
    field.value = Array.isArray(context[key]) ? context[key].join(', ') : context[key];
    field.maxLength = ['notes', 'correction'].includes(key) ? 2000 : 200;
    label.append(field);
    form.append(label);
    fields[key] = field;
  }
  const label = node('label', 'Correction status'),
    select = node('select');
  for (const value of ['none', 'open', 'resolved']) {
    const option = node('option', value);
    option.value = value;
    select.append(option);
  }
  select.value = context.status;
  label.append(select);
  form.append(label);
  const result = node('p'),
    save = node('button', 'Save context and correction'),
    cancel = node('button', 'Cancel');
  result.setAttribute('role', 'status');
  cancel.type = 'button';
  cancel.onclick = () => dialog.close();
  form.append(save, cancel, result);
  form.onsubmit = async (e) => {
    e.preventDefault();
    save.disabled = true;
    try {
      const input = {
        assetId: context.assetId,
        identity: context.identity,
        revision: context.revision,
        status: select.value,
      };
      for (const [key, field] of Object.entries(fields))
        input[key] = ['people', 'tags'].includes(key)
          ? field.value
              .split(',')
              .map((v) => v.trim())
              .filter(Boolean)
          : field.value.trim();
      const response = await fetch('/api/footage-search', {
        method: 'POST',
        headers: {'Content-Type': 'application/json', 'X-FireVault-Token': token},
        body: JSON.stringify(input),
      });
      const data = await response.json();
      if (!response.ok || !data.ok) throw new Error(data.error || 'Save failed');
      dialog.close();
      await saved();
    } catch (error) {
      result.textContent = error.message;
    } finally {
      save.disabled = false;
    }
  };
  dialog.append(form);
  dialog.onclose = () => dialog.remove();
  document.body.append(dialog);
  dialog.showModal();
}
