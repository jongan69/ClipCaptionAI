const status = document.querySelector('#status');
function list(id, rows) {
  const element = document.querySelector(id);
  element.replaceChildren(
    ...(rows.length ? rows : ['None']).map((text) => {
      const li = document.createElement('li');
      li.textContent = text;
      return li;
    }),
  );
}
async function refresh() {
  status.textContent = 'Loading worker status…';
  try {
    const response = await fetch('/api/workers', {cache: 'no-store'});
    if (!response.ok) throw new Error(`Status unavailable (${response.status})`);
    const data = await response.json();
    await network();
    status.textContent = data.enabled
      ? `${data.error || 'Host running'}. ${data.transferPolicy}. Transcription: ${data.transcriptVersion || 'awaiting processor qualification'}.`
      : data.message;
    list(
      '#workers',
      (data.workers || []).map(
        (w) => `${w.id}: ${w.online ? 'online' : 'offline'} · ${JSON.stringify(w.capabilities)}`,
      ),
    );
    list('#counts', [
      ...(data.counts || []).map((r) => `${r.state}: ${r.count}`),
      ...(data.projectionCounts || []).map((r) => `Catalog import ${r.state}: ${r.count}`),
    ]);
    list(
      '#holds',
      (data.holds || []).map((r) => `${r.asset}: ${r.reason}`),
    );
    list(
      '#jobs',
      (data.jobs || []).map(
        (r) => `${r.spec.assetId} · ${r.spec.task} · ${r.state} · attempt ${r.attempt}`,
      ),
    );
  } catch (error) {
    status.textContent = `Unable to refresh. ${error.message}. Retry when FireVault is reachable.`;
  }
}
document.querySelector('#refresh').addEventListener('click', refresh);
void refresh();

let networkToken;
async function network(action) {
  const response = await fetch(
    '/api/worker-network',
    action
      ? {
          method: 'POST',
          headers: {'Content-Type': 'application/json', 'x-firevault-token': networkToken},
          body: JSON.stringify({action}),
        }
      : {cache: 'no-store'},
  );
  if (!response.ok) throw new Error(`Transfer policy unavailable (${response.status})`);
  const state = await response.json();
  networkToken = state.token;
  document.querySelector('#network').textContent =
    `${state.allowed ? 'Transfers allowed' : 'Transfers held'} · ${state.mode}. ${state.reason || ''} ${state.expiresAt ? `Confirmation expires ${new Date(state.expiresAt).toLocaleString()}.` : ''}`;
}
for (const button of document.querySelectorAll('[data-network]')) {
  button.addEventListener('click', async () => {
    button.disabled = true;
    try {
      await network(button.dataset.network);
    } catch (error) {
      document.querySelector('#network').textContent = error.message;
    } finally {
      button.disabled = false;
    }
  });
}
