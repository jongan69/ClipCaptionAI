import {footageName} from './media-names.js';
const statusNode = document.getElementById('status'),
  cards = document.getElementById('cards');
let data = [],
  selected = 'All';
function render() {
  cards.replaceChildren();
  const items = data.filter((item) => selected === 'All' || item.filesGroup === selected);
  document.getElementById('empty').hidden = items.length > 0;
  for (const item of items) {
    const card = document.createElement('article');
    card.className = 'card';
    const title = document.createElement('h3');
    title.textContent = footageName(item.name);
    const group = document.createElement('p');
    group.textContent = item.filesGroup;
    const video = document.createElement('video');
    video.controls = true;
    video.preload = 'none';
    video.playsInline = true;
    video.src = item.source === 'edit' ? `/generated/${item.id}` : `/media/${item.id}`;
    video.style.width = '100%';
    const download = document.createElement('a');
    download.href = video.src;
    download.textContent = 'Open / download video';
    card.append(title, group, video, download);
    cards.append(card);
  }
}
async function refresh() {
  try {
    const response = await fetch('/api/files');
    const result = await response.json();
    if (!response.ok || !result.ok) throw new Error(result.error || 'Library unavailable');
    data = result.items;
    statusNode.textContent = result.error
      ? `Needs attention: ${result.error}`
      : `${result.count} videos · ${result.phase} · ${result.skipped.length} unavailable or withheld`;
    const c = result.connection;
    document.getElementById('connection').textContent =
      `${c.smb} — ${c.shareConfigured ? 'Share configured; device login still required' : 'Mac sharing setup required'}`;
    const groups = document.getElementById('groups');
    groups.replaceChildren();
    for (const name of ['All', ...new Set(data.map((item) => item.filesGroup))]) {
      const button = document.createElement('button');
      button.textContent = name;
      button.type = 'button';
      button.onclick = () => {
        selected = name;
        render();
      };
      groups.append(button);
    }
    render();
  } catch (error) {
    statusNode.textContent = `Could not refresh: ${error.message}. Retry by reloading.`;
  }
}
void refresh();
