import {readFile} from 'node:fs/promises';

// A router collector owns this short-lived measurement. Missing/stale evidence
// never grants permission; quiet hours and Mac-only counters are not proof.
export function transferDecision(sample, now = Date.now()) {
  const age = now - Date.parse(sample?.measuredAt);
  if (!Number.isFinite(age) || age < 0 || age > 15000)
    return 'Bulk transfers held: fresh router-wide traffic measurements are required.';
  if (sample.lanBusy !== false)
    return 'Bulk transfers held: local-network activity is unknown or busy.';
  if (sample.scope !== 'router-wan' || sample.streaming !== false)
    return 'Bulk transfers held: a stream is active or stream status is unknown.';
  const rates = [sample.uploadBps, sample.downloadBps];
  if (rates.some((rate) => !Number.isFinite(rate) || rate < 0 || rate > 64 * 1024))
    return 'Bulk transfers held: the network is busy.';
  if (!Number.isFinite(sample.quietSeconds) || sample.quietSeconds < 120)
    return 'Bulk transfers held: waiting for two minutes of quiet network traffic.';
  return null;
}
export async function readTransferState(file, now = Date.now()) {
  let sample;
  try {
    sample = JSON.parse(await readFile(file, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT')
      return {
        allowed: false,
        reason: 'Bulk transfers held: router measurement is unreadable.',
        measurement: null,
      };
  }
  const reason = transferDecision(sample, now);
  const measurement = sample
    ? Object.fromEntries(
        [
          'measuredAt',
          'scope',
          'lanBusy',
          'streaming',
          'uploadBps',
          'downloadBps',
          'quietSeconds',
        ].map((k) => [k, sample[k] ?? null]),
      )
    : null;
  return {allowed: !reason, reason, measurement};
}
export function createTransferGate(file) {
  const inspect = () => readTransferState(file);
  const gate = async () => {
    const state = await inspect();
    if (!state.allowed) throw Object.assign(new Error(state.reason), {code: 'network-held'});
  };
  gate.inspect = inspect;
  return gate;
}
