import {readFile, writeFile, rename} from 'node:fs/promises';
import path from 'node:path';

export function sourceUrl(value) {
  if (typeof value !== 'string' || value.length > 2048) return null;
  try {
    const url = new URL(value);
    const host = url.hostname.replace(/^www\./, '');
    if (
      !['https:', 'http:'].includes(url.protocol) ||
      url.username ||
      url.password ||
      url.port ||
      ![
        'kick.com',
        'twitch.tv',
        'clips.twitch.tv',
        'youtube.com',
        'youtu.be',
        'tiktok.com',
      ].includes(host)
    )
      return null;
    return url.href;
  } catch {
    return null;
  }
}
export async function recordSource(directory, result, value) {
  const url = sourceUrl(value);
  if (!url) return;
  const file = path.join(directory, '.source-' + result.asset.id + '.json');
  const receipt = JSON.stringify({sha256: result.sha256, sourceUrl: url});
  await writeFile(file + '.tmp', receipt, {mode: 0o600});
  await rename(file + '.tmp', file);
}
export async function readSource(directory, id, sha256) {
  try {
    const receipt = JSON.parse(
      await readFile(path.join(directory, '.source-' + id + '.json'), 'utf8'),
    );
    if (receipt.sha256 !== sha256)
      throw new Error('Source attribution no longer matches the footage.');
    return sourceUrl(receipt.sourceUrl);
  } catch (error) {
    if (error.code === 'ENOENT') return null;
    throw error;
  }
}
