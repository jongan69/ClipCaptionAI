const SHA256 = /^[a-f0-9]{64}$/;
const RECIPE = 'firevault-pcm-s16le-mono-16k/1';
const MAX_BYTES = 7200 * 16000 * 2;

export function canonicalAudioInput({sourceIdentity, sourceSha256, streamIndex, pcmSha256, bytes}) {
  if (
    ![sourceIdentity, sourceSha256, pcmSha256].every(
      (value) => typeof value === 'string' && value.length === 64 && SHA256.test(value),
    ) ||
    !Number.isSafeInteger(streamIndex) ||
    streamIndex < 0 ||
    !Number.isSafeInteger(bytes) ||
    bytes <= 0 ||
    bytes > MAX_BYTES ||
    bytes % 2 !== 0
  )
    throw new TypeError('Invalid canonical audio observation');
  return Object.freeze({
    sourceIdentity,
    sourceSha256,
    streamIndex,
    recipe: RECIPE,
    sampleRate: 16000,
    channels: 1,
    format: 's16le',
    pcmSha256,
    bytes,
    samples: bytes / 2,
  });
}

// The caller supplies fresh, server-observed source identity and PCM digest/size.
export function validateCanonicalAudioInput(manifest, observation) {
  const expected = canonicalAudioInput(observation);
  const entries = Object.entries(expected);
  if (
    !manifest ||
    typeof manifest !== 'object' ||
    Object.keys(manifest).length !== entries.length ||
    entries.some(([key, value]) => !Object.hasOwn(manifest, key) || manifest[key] !== value)
  )
    throw new TypeError('Canonical audio does not match source and PCM observations');
  return expected;
}
