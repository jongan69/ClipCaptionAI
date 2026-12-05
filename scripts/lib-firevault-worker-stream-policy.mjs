import {readFile, writeFile, rename} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';

const windowMs = 2 * 60 * 60 * 1000;
export function createWorkerStreamPolicy({file, fallback, clock = Date.now}) {
  async function routerState() {
    if (fallback.inspect) return {...(await fallback.inspect()), mode: 'router-telemetry'};
    try {
      await fallback();
      return {allowed: true, mode: 'router-telemetry', measurement: null};
    } catch (error) {
      if (error.code !== 'network-held') throw error;
      return {allowed: false, mode: 'router-telemetry', measurement: null, reason: error.message};
    }
  }
  async function inspect() {
    let record;
    try {
      record = JSON.parse(await readFile(file, 'utf8'));
    } catch (error) {
      if (error.code === 'ENOENT') return routerState();
      return {
        allowed: false,
        mode: 'invalid',
        measurement: null,
        reason: 'Stream confirmation unreadable; transfers held.',
      };
    }
    if (record.mode === 'router-telemetry') return routerState();
    const age = clock() - Date.parse(record.confirmedAt);
    const expires = Date.parse(record.expiresAt);
    const allowed =
      record.mode === 'operator-stream-state' &&
      record.streaming === false &&
      age >= 0 &&
      age < windowMs &&
      expires > clock() &&
      expires <= Date.parse(record.confirmedAt) + windowMs;
    return {
      allowed,
      mode: 'operator-stream-state',
      measurement: null,
      streaming: record.streaming === true ? true : record.streaming === false ? false : null,
      confirmedAt: record.confirmedAt || null,
      expiresAt: record.expiresAt || null,
      reason: allowed ? null : 'Streams live, unknown, or confirmation expired; transfers held.',
    };
  }
  async function update(action) {
    if (!['allow-no-streams', 'hold-streams', 'require-telemetry'].includes(action))
      throw new Error('Invalid stream policy action');
    const now = clock();
    const record =
      action === 'require-telemetry'
        ? {mode: 'router-telemetry'}
        : {
            mode: 'operator-stream-state',
            streaming: action === 'hold-streams',
            confirmedAt: new Date(now).toISOString(),
            expiresAt: new Date(now + windowMs).toISOString(),
          };
    const temporary = `${file}.${randomUUID()}.tmp`;
    await writeFile(temporary, JSON.stringify(record), {mode: 0o600, flag: 'wx'});
    await rename(temporary, file);
    return inspect();
  }
  const gate = async () => {
    const state = await inspect();
    if (!state.allowed) throw Object.assign(new Error(state.reason), {code: 'network-held'});
  };
  gate.inspect = inspect;
  return {gate, update};
}

export async function workerNetworkRoute({
  req,
  res,
  url,
  workerHost,
  authorize,
  body,
  json,
  token,
}) {
  if (url.pathname !== '/api/worker-network') return false;
  if (!workerHost) {
    json(res, 503, {error: 'Worker host disabled'});
    return true;
  }
  if (req.method === 'POST') {
    authorize(req);
    await workerHost.setStreamState((await body(req)).action);
  } else if (req.method !== 'GET') {
    json(res, 405, {error: 'GET or POST required'});
    return true;
  }
  json(res, 200, {token, ...(await workerHost.transferStatus())});
  return true;
}
