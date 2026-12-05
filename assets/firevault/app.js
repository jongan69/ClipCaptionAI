import {footageName} from './media-names.js';
import {finishingLabel, progressLabel} from './finishing-label.js';
import {discoveryQuery, resetDiscovery} from './discovery.js';
import {openLinkedMoment} from './moment-handoff.js';
const $ = (id) => document.getElementById(id);
let vmOrigin = '',
  scope = 'review',
  offset = 0,
  token = '',
  selected = null,
  cloudSelection = null,
  editPlan = null,
  plannedPrompt = '',
  requestId = '',
  controller = null,
  loadSerial = 0,
  items = [],
  lastUpdate = '',
  searchTimer;
async function api(url, options = {}) {
  const response = await fetch(url, options);
  const result = await response.json();
  if (!response.ok || !result.ok) throw new Error(result.error || 'Request failed.');
  return result;
}
function element(tag, text, className) {
  const node = document.createElement(tag);
  node.textContent = text;
  if (className) node.className = className;
  return node;
}
function meter(node, value) {
  if (Number.isFinite(value)) {
    node.value = value;
    node.setAttribute('aria-valuetext', `${value}%`);
  } else {
    node.removeAttribute('value');
    node.setAttribute('aria-valuetext', 'Working');
  }
}
function loading(active, message) {
  $('loading').hidden = !active;
  $('cards').setAttribute('aria-busy', String(active));
  if (message) $('status').textContent = message;
}
function sourceLabel(item) {
  return item.source === 'vm'
    ? item.location || 'Stream VM'
    : item.source === 'edit'
      ? 'Mac edit'
      : item.location || 'Archive';
}
function playable(item) {
  return !item.offline && (item.source === 'local' || Boolean(item.preview));
}
function openVideo(item) {
  document.dispatchEvent(new CustomEvent('firevault:asset', {detail: {id: item.id}}));
  cloudSelection = item.source === 'vm' ? item : null;
  $('copyStatus').textContent = '';
  $('copyProgress').hidden = true;
  selected = item.source === 'local' ? item : null;
  editPlan = null;
  $('planBox').hidden = true;
  $('editStatus').textContent = '';
  $('videoError').textContent = '';
  $('videoTitle').textContent = footageName(item.name);
  $('viewer').hidden = false;
  $('videoLoad').hidden = false;
  meter($('bufferProgress'), null);
  $('bufferText').textContent = 'Connecting to video…';
  const url =
    item.source === 'vm'
      ? `/cloud/${item.id}/video`
      : item.source === 'edit'
        ? `/generated/${item.id}`
        : `/media/${item.id}`;
  $('player').src = url;
  $('download').href = url;
  $('download').textContent = 'Download video';
  $('editForm').hidden = !selected;
  $('cloudActions').hidden = item.source !== 'vm';
  $('cloudStudio').hidden = !vmOrigin;
  if (vmOrigin) $('cloudStudio').href = `${vmOrigin}/studio?clip=${encodeURIComponent(item.id)}`;
  $('sourceInfo').textContent = `${sourceLabel(item)} · ${item.folder || ''}`;
  if (item.youtube)
    $('sourceInfo').textContent +=
      ` · Original ${item.youtube.id} · ${item.youtube.start ?? '?'}s–${item.youtube.end ?? '?'}s`;
  $('close').focus();
}
function card(item) {
  const node = element('button', '', 'card');
  node.type = 'button';
  node.dataset.id = item.id;
  const art = element('div', '', 'art'),
    fallback = element(
      'span',
      playable(item) ? '▶' : item.offline ? 'Offline' : 'Processing',
      'previewFallback',
    );
  art.append(fallback);
  const thumbnail =
    item.source === 'local'
      ? `/thumbnail/${item.id}`
      : item.source === 'vm' && item.thumbnail
        ? `/cloud/${item.id}/thumbnail`
        : null;
  if (thumbnail && !item.offline) {
    const image = document.createElement('img');
    image.alt = '';
    image.loading = 'lazy';
    image.decoding = 'async';
    image.onload = () => {
      fallback.hidden = true;
    };
    image.onerror = () => {
      image.hidden = true;
      fallback.textContent = playable(item) ? '▶ Preview available' : 'Preview pending';
    };
    image.src = thumbnail;
    art.append(image);
  }
  node.append(art);
  const content = element('div', '', 'cardbody');
  content.append(
    element('div', sourceLabel(item), 'tag'),
    element('strong', footageName(item.name)),
    element('small', item.folder || ''),
    element(
      'small',
      item.ingestedAt
        ? `Ingested ${new Date(item.ingestedAt).toLocaleString()}`
        : 'Import date unavailable',
    ),
    element('small', item.reviewLabel || ''),
  );
  const state = item.offline
    ? 'Drive disconnected'
    : item.source === 'vm'
      ? item.mediaRemoved
        ? 'Media no longer on VM'
        : item.status
      : item.source === 'edit'
        ? item.status
        : `${(item.bytes / 1024 ** 2).toFixed(0)} MB`;
  content.append(element('small', state, 'itemState'));
  if (['running', 'rendering', 'queued', 'capturing'].includes(item.status)) {
    const p = document.createElement('progress');
    p.max = 100;
    meter(p, ['running', 'rendering'].includes(item.status) ? item.percent : null);
    content.append(p, element('small', progressLabel(item), 'itemProgress'));
  }
  if (item.finishing) content.append(element('small', finishingLabel(item.finishing)));
  if (item.error) content.append(element('small', item.error));
  node.append(content);
  node.disabled = !playable(item);
  node.onclick = () => openVideo(item);
  if (!item.versions?.length) return node;
  const wrapper = element('div', '', 'versionStack');
  const details = element('details');
  details.append(element('summary', `${item.versions.length} versions · ${item.groupBasis}`));
  for (const version of item.versions) {
    const button = element('button', footageName(version.name));
    button.type = 'button';
    button.onclick = () => openVideo(version);
    details.append(button);
  }
  wrapper.append(node, details);
  return wrapper;
}
async function load(append = false, quiet = false) {
  const serial = ++loadSerial;
  controller?.abort();
  controller = new AbortController();
  if (!quiet) loading(true, append ? 'Loading more videos…' : 'Loading library…');
  const nextOffset = append ? offset : 0;
  const start = performance.now();
  const reviewing = scope === 'review' && !($('searchAll').checked && $('search').value.trim());
  try {
    const data = await api(
      `/api/library?${discoveryQuery(scope)}&scope=${['review', 'shortlist'].includes(scope) ? 'all' : scope}&view=${reviewing ? 'review' : scope === 'shortlist' ? 'shortlist' : 'all'}&q=${encodeURIComponent($('search').value)}&offset=${nextOffset}&available=${scope === 'edits' ? false : !$('showUnavailable').checked}`,
      {signal: controller.signal},
    );
    if (serial !== loadSerial) return;
    token = data.token;
    const storage = $('discoveryStorage'),
      selected = storage.value;
    const labels = data.discovery?.storageLocations ?? [];
    if (selected && !labels.includes(selected)) labels.push(selected);
    storage.replaceChildren(
      new Option('All storage locations', ''),
      ...labels.map((label) => new Option(label, label)),
    );
    storage.value = selected;
    if (!append) {
      items = [];
      $('cards').replaceChildren();
    }
    const fragment = document.createDocumentFragment();
    for (const item of data.items) {
      items.push(item);
      fragment.append(card(item));
    }
    $('cards').append(fragment);
    offset = nextOffset + data.items.length;
    $('more').hidden = offset >= data.total;
    $('status').textContent = reviewing
      ? `${data.total.toLocaleString()} review groups · ${data.candidateCount} candidate versions · ${data.archiveTotal} available assets in All footage. Suggestions, not approved posts.`
      : `${data.total.toLocaleString()} results · ${Math.round(performance.now() - start)} ms`;
    if (data.curation?.after && !data.curation.includeArchive)
      $('status').textContent += ' · Current content; archive/support files hidden.';
    if (!data.items.length && !append)
      $('cards').append(element('p', 'No matches. Try fewer words or another source.', 'empty'));
  } catch (error) {
    if (error.name !== 'AbortError') {
      $('status').textContent = error.message;
      $('more').hidden = true;
    }
  } finally {
    if (serial === loadSerial) loading(false);
  }
}
function updateCard(job) {
  const item = items.find((row) => row.id === job.id);
  if (!item) return;
  if (item.status !== job.status) {
    Object.assign(item, job);
    if (job.status === 'ready') item.preview = `/generated/${job.id}`;
    const node = [...$('cards').children].find((n) => n.dataset.id === job.id);
    if (node) node.replaceWith(card(item));
    return;
  }
  const node = [...$('cards').children].find((n) => n.dataset.id === job.id);
  const progress = node?.querySelector('progress');
  if (progress) meter(progress, job.status === 'rendering' ? job.percent : null);
  const text = node?.querySelector('.itemProgress');
  if (text) text.textContent = progressLabel(job);
}
async function refreshStatus() {
  try {
    const data = await api('/api/status');
    vmOrigin = data.cloud?.origin || '';
    for (const link of document.querySelectorAll('[data-vm-route]')) {
      link.hidden = !vmOrigin;
      if (vmOrigin) link.href = vmOrigin + link.dataset.vmRoute;
    }
    const camera = data.camera;
    if (camera) {
      $('cameraStatus').textContent =
        camera.error ||
        camera.message ||
        (camera.phase === 'waiting'
          ? 'Automatic intake: connect a footage drive or camera card. Originals stay untouched.'
          : `${camera.device}: ${camera.phase} · ${camera.completed}/${camera.total} files${camera.file ? ` · ${camera.file} · ${camera.percent}%` : ''}`);
      $('cameraProgress').hidden = !['copying', 'verifying'].includes(camera.phase);
      meter($('cameraProgress'), camera.percent);
    }
    const production = data.production;
    $('productionStatus').textContent = production
      ? production.error ||
        `Automatic edits: ${production.phase} · ${production.verified} sources verified on VM · ${production.pending} waiting · ${production.held ?? 0} held${production.file ? ` · ${production.file}` : ''}${production.phase === 'uploading' ? ` · ${production.percent ?? 0}%` : ''}`
      : 'Automatic edits: transfer bridge awaiting service update.';
    const transfer = data.transfers?.find((row) => row.id === cloudSelection?.id);
    if (transfer) {
      $('copyProgress').hidden = false;
      meter($('copyProgress'), transfer.percent);
      $('copyStatus').textContent = transfer.error || `${transfer.status} · ${transfer.percent}%`;
    }
    const devices = data.local.devices;
    $('localCount').textContent = devices.reduce((sum, d) => sum + d.count, 0).toLocaleString();
    $('vmCount').textContent = (data.cloud?.count ?? 0).toLocaleString();
    $('editCount').textContent = data.generations.length.toLocaleString();
    const summary = devices.map(
      (d) =>
        `${d.label}: ${!d.online ? 'offline' : d.phase === 'ready' ? `${d.count.toLocaleString()} indexed` : d.phase === 'indexing' ? `${d.percent}% (${d.processed.toLocaleString()}/${d.total.toLocaleString()})` : d.phase === 'error' ? d.error : 'discovering files…'}`,
    );
    if (data.cloud)
      summary.push(
        `Stream VM: ${data.cloud.phase === 'ready' ? 'catalog updated' : data.cloud.phase}`,
      );
    if (data.cloud?.transferHold) summary.push(data.cloud.transferHold);
    $('sourceStatus').textContent =
      summary.join(' · ') + (data.local.error ? ` · ${data.local.error}` : '');
    const active = devices.find((d) => d.phase === 'indexing' || d.phase === 'discovering');
    $('indexProgress').hidden = !active;
    if (active) meter($('indexProgress'), active.percent);
    for (const job of data.generations) updateCard(job);
    const update = JSON.stringify([
      devices.map((d) => d.count),
      data.cloud?.updatedAt,
      data.generations.map((j) => j.status),
    ]);
    if (lastUpdate && update !== lastUpdate && $('viewer').hidden && window.scrollY < 300)
      void load(false, true);
    lastUpdate = update;
  } catch (error) {
    $('sourceStatus').textContent = `Connection interrupted: ${error.message}. Retrying…`;
  }
}
$('searchForm').onsubmit = (event) => {
  event.preventDefault();
  clearTimeout(searchTimer);
  void load();
};
$('search').oninput = () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => void load(), 180);
};
for (const button of document.querySelectorAll('[data-scope]'))
  button.onclick = () => {
    scope = button.dataset.scope;
    document
      .querySelectorAll('[data-scope]')
      .forEach((b) => b.classList.toggle('active', b === button));
    void load();
  };
$('more').onclick = () => void load(true);
document.addEventListener('firevault:review-saved', () => void load());
$('searchAll').onchange = () => void load();
for (const id of [
  'includeArchive',
  'discoverySort',
  'discoveryDate',
  'discoveryAfter',
  'discoveryBefore',
  'discoveryStorage',
  'discoveryFolder',
])
  $(id).onchange = () => void load();
$('clearDiscovery').onclick = () => {
  resetDiscovery();
  void load();
};
$('showUnavailable').onchange = () => void load();
$('close').onclick = () => {
  $('player').pause();
  $('player').removeAttribute('src');
  $('player').load();
  $('viewer').hidden = true;
};
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') $('close').click();
});
$('player').onwaiting = () => {
  $('videoLoad').hidden = false;
  $('bufferText').textContent = 'Buffering video…';
};
$('player').onloadstart = () => {
  $('videoLoad').hidden = false;
  meter($('bufferProgress'), null);
};
$('player').onprogress = () => {
  const video = $('player');
  if (video.buffered.length && Number.isFinite(video.duration)) {
    const percent = Math.min(
      100,
      Math.round((video.buffered.end(video.buffered.length - 1) / video.duration) * 100),
    );
    meter($('bufferProgress'), percent);
    $('bufferText').textContent = `${percent}% buffered · you can play before 100%`;
  }
};
$('player').oncanplay = () => {
  $('videoLoad').hidden = true;
};
$('player').onplaying = () => {
  $('videoLoad').hidden = true;
};
$('player').onerror = () => {
  $('videoLoad').hidden = true;
  $('videoError').textContent =
    'Video unavailable or unsupported by this browser. Download it, or create a short MP4 edit for playback.';
};
$('prompt').oninput = () => {
  editPlan = null;
  $('planBox').hidden = true;
};
async function submit(url, input) {
  return api(url, {
    method: 'POST',
    headers: {'Content-Type': 'application/json', 'X-FireVault-Token': token},
    body: JSON.stringify(input),
  });
}
$('copyCloud').onclick = async () => {
  if (!cloudSelection) return;
  const id = cloudSelection.id;
  $('copyCloud').disabled = true;
  $('copyStatus').textContent = 'Starting copy…';
  try {
    const result = await submit('/api/cloud/import', {id});
    if (cloudSelection?.id === id) openVideo(result.asset);
    void load(false, true);
  } catch (error) {
    $('copyStatus').textContent = error.message;
  } finally {
    $('copyCloud').disabled = false;
  }
};
$('editForm').onsubmit = async (event) => {
  event.preventDefault();
  if (!selected) return;
  $('planButton').disabled = true;
  $('editStatus').textContent = 'Reading source duration and planning…';
  $('editBusy').hidden = false;
  try {
    plannedPrompt = $('prompt').value.trim();
    const result = await submit('/api/plan', {sourceId: selected.id, prompt: plannedPrompt});
    editPlan = result.plan;
    requestId = result.requestId;
    $('planText').textContent =
      `New MP4: ${editPlan.start}s → ${editPlan.end}s. Audio ${editPlan.mute ? 'muted' : 'preserved'}. Original unchanged.`;
    $('planBox').hidden = false;
    $('editStatus').textContent = 'Ready to create.';
  } catch (error) {
    $('editStatus').textContent = error.message;
  } finally {
    $('planButton').disabled = false;
    $('editBusy').hidden = true;
  }
};
$('create').onclick = async () => {
  if (!selected || !editPlan) return;
  $('create').disabled = true;
  try {
    await submit('/api/generations', {
      sourceId: selected.id,
      prompt: plannedPrompt,
      plan: editPlan,
      requestId,
    });
    $('editStatus').textContent = 'Edit queued. Its percentage will appear in Edit generations.';
    $('planBox').hidden = true;
    editPlan = null;
  } catch (error) {
    $('editStatus').textContent = error.message;
  } finally {
    $('create').disabled = false;
  }
};
$('upload').onchange = () => {
  const file = $('upload').files[0];
  if (!file) return;
  if (file.size > 25 * 1000 ** 3) {
    $('uploadStatus').textContent = 'Choose a video up to 25 GB.';
    $('upload').value = '';
    return;
  }
  const xhr = new XMLHttpRequest();
  xhr.open('POST', `/api/uploads?name=${encodeURIComponent(file.name)}`);
  xhr.setRequestHeader('X-FireVault-Token', token);
  xhr.setRequestHeader('Content-Type', 'application/octet-stream');
  $('uploadProgress').hidden = false;
  $('upload').disabled = true;
  meter($('uploadProgress'), 0);
  $('uploadStatus').textContent = `Uploading ${file.name}…`;
  xhr.upload.onprogress = (event) => {
    if (event.lengthComputable) {
      const percent = Math.floor((event.loaded / event.total) * 100);
      meter($('uploadProgress'), percent);
      $('uploadStatus').textContent =
        percent === 100 ? '100% transferred · validating video…' : `Uploading ${percent}%`;
    }
  };
  xhr.onload = () => {
    try {
      const result = JSON.parse(xhr.responseText);
      if (xhr.status !== 201) throw new Error(result.error || 'Upload failed.');
      $('uploadStatus').textContent = 'Upload complete. Video added to the library.';
      void load();
    } catch (error) {
      $('uploadStatus').textContent = error.message;
    }
  };
  xhr.onerror = () => {
    $('uploadStatus').textContent = 'Upload interrupted. Choose the file again to retry.';
  };
  xhr.onloadend = () => {
    $('upload').disabled = false;
    $('upload').value = '';
  };
  xhr.send(file);
};
$('exportFeedback').onclick = () => {
  const file = new Blob([`FireVault LAN v2\n\n${$('feedback').value}`], {type: 'text/plain'});
  const url = URL.createObjectURL(file);
  const link = element('a', '');
  link.href = url;
  link.download = 'firevault-feedback.txt';
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};
void load();
void openLinkedMoment({search: location.search, api, openVideo, ui: $}).catch((error) => {
  $('status').textContent = error.message;
});
void refreshStatus();
setInterval(() => {
  if (document.visibilityState === 'visible') void refreshStatus();
}, 3000);
