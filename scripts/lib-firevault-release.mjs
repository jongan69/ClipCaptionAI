import {readFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
const bytes = await readFile(new URL('../contracts/content-system-v1.json', import.meta.url));
const contract = JSON.parse(bytes);
if (!/^\d{4}\.\d{2}\.\d{2}\.\d+$/.test(contract.release))
  throw new Error('Invalid content release identity.');
export const contentRelease = Object.freeze({
  id: contract.release,
  contract: contract.id,
  protocol: contract.version,
  sha256: createHash('sha256').update(bytes).digest('hex'),
});
export function peerReleaseStatus(peer) {
  const compatible =
    peer?.id === contentRelease.id &&
    peer.contract === contentRelease.contract &&
    peer.protocol === contentRelease.protocol &&
    peer.sha256 === contentRelease.sha256;
  return {
    compatible,
    expected: contentRelease,
    observed: peer ?? null,
    error: compatible
      ? null
      : 'Content release mismatch or missing identity; deploy the same qualified release on both hosts.',
  };
}
export function requirePeerRelease(peer) {
  const state = peerReleaseStatus(peer);
  if (!state.compatible) {
    const error = new Error(state.error);
    error.code = 'release-mismatch';
    throw error;
  }
}
