let notice;
let message;
export function toast(text) {
  if (!notice) {
    notice = document.createElement('aside');
    notice.className = 'fv-toast';
    message = document.createElement('span');
    message.setAttribute('role', 'status');
    message.setAttribute('aria-live', 'polite');
    const close = document.createElement('button');
    close.type = 'button';
    close.textContent = 'Dismiss';
    close.onclick = () => {
      notice.hidden = true;
    };
    notice.append(message, close);
    document.body.append(notice);
  }
  notice.hidden = false;
  message.textContent = text;
}
function mediaUrl(value) {
  const url = new URL(value, location.href);
  return url.origin === location.origin &&
    /^\/(media\/[^/]+|generated\/[^/]+|cloud\/[^/]+\/video)$/.test(url.pathname)
    ? url
    : null;
}
function saveLink(link, url) {
  url.hash = '';
  url.searchParams.set('download', '1');
  if (link.href !== url.href) link.href = url.href;
  link.download = '';
  link.classList.add('fv-save');
  link.dataset.fvSave = 'true';
}
function enhance() {
  for (const video of document.querySelectorAll('video')) {
    video.setAttribute('playsinline', '');
    const url = mediaUrl(video.getAttribute('src') || '');
    let actions = video.nextElementSibling;
    if (!actions?.classList.contains('fv-media-actions')) {
      actions = document.createElement('div');
      actions.className = 'fv-media-actions';
      const link =
        video.id === 'player' ? document.getElementById('download') : document.createElement('a');
      link.textContent = 'Save video';
      const help = document.createElement('details');
      const summary = document.createElement('summary');
      summary.textContent = 'Save to Photos / Gallery';
      const instructions = document.createElement('p');
      instructions.textContent =
        'iPhone: download, then open the video in Files → Downloads → Share → Save Video. Android: open Downloads in Files, then use your Gallery or Photos app. If Save Video is unavailable, the original format may not be supported; use a compatible MP4 edit. This saves the full clip, not just the selected time range.';
      help.append(summary, instructions);
      actions.append(link, help);
      video.after(actions);
    }
    actions.hidden = !url;
    if (url) saveLink(actions.querySelector('a'), url);
  }
  for (const source of document.querySelectorAll(
    'a[href]:not([download]):not([data-fv-save]):not(#download)',
  )) {
    const url = mediaUrl(source.href);
    if (!url) continue;
    let save = source.nextElementSibling;
    if (!save?.classList.contains('fv-source-save')) {
      save = document.createElement('a');
      save.className = 'fv-source-save';
      save.textContent = 'Save full video';
      save.title =
        'Downloads the full source, not only the selected time range. Open it in Files to save to Photos / Gallery.';
      source.after(save);
    }
    saveLink(save, url);
  }
  for (const link of document.querySelectorAll('a[download], #download')) {
    const url = mediaUrl(link.getAttribute('href') || '');
    if (url) saveLink(link, url);
  }
}
document.addEventListener('click', async (event) => {
  const link = event.target.closest?.('a[data-fv-save]');
  if (!link || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  if (link.getAttribute('aria-busy') === 'true') return;
  const href = link.href;
  link.setAttribute('aria-busy', 'true');
  toast('Checking video availability…');
  try {
    const response = await fetch(href, {method: 'HEAD', signal: AbortSignal.timeout(15000)});
    if (!response.ok)
      throw new Error(
        `Video unavailable (HTTP ${response.status}). Try again when its source is online.`,
      );
    const download = document.createElement('a');
    download.href = href;
    download.download = '';
    document.body.append(download);
    download.click();
    download.remove();
    toast(
      'Download requested. Check your browser’s Downloads for progress, then open Files to save to Photos / Gallery.',
    );
  } catch (error) {
    toast(
      error.name === 'TimeoutError' ? 'Video check timed out. Please try again.' : error.message,
    );
  } finally {
    link.removeAttribute('aria-busy');
  }
});
// Observe source changes as viewers and paginated cards reuse DOM elements.
const observer = new MutationObserver(() => {
  observer.disconnect();
  enhance();
  observe();
});
function observe() {
  observer.observe(document.body, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ['src', 'href'],
  });
}
enhance();
observe();
