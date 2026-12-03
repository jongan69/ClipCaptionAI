export function tiktokLiveUrl(value) {
  const url = new URL(value);
  if (
    url.protocol !== 'https:' ||
    !['www.tiktok.com', 'tiktok.com'].includes(url.hostname) ||
    url.username ||
    url.password ||
    url.port ||
    !/^\/@[a-zA-Z0-9_.]{1,40}\/live\/?$/.test(url.pathname)
  )
    throw new Error('Use a canonical https://www.tiktok.com/@creator/live URL.');
  return 'https://www.tiktok.com' + url.pathname.replace(/\/$/, '');
}
export function liveFormat(metadata) {
  if (metadata.is_live !== true) return null;
  for (const id of ['flv-hd', 'flv-hd1', 'hls-hd', 'rtmp-pull']) {
    const format = metadata.formats?.find((row) => row.format_id === id);
    if (format && new URL(format.url).protocol === 'https:') return format;
  }
  throw new Error('No supported live video format was returned.');
}
export function captureSeconds(deadline, now = Date.now()) {
  return Math.max(0, Math.min(300, Math.floor((deadline - now) / 1000)));
}
