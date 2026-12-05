import path from 'node:path';
import {mkdir, open, rename, rm, writeFile, statfs} from 'node:fs/promises';
import {randomUUID, createHash} from 'node:crypto';
export const maxGradePackageBytes = 256 * 1024 ** 2;
export async function receiveGradePackage(req, directory, {maxBytes = maxGradePackageBytes} = {}) {
  if (req.headers['content-type']?.split(';')[0] !== 'application/zip')
    throw new Error('Send an application/zip package');
  const declared = Number(req.headers['content-length']);
  if (!Number.isSafeInteger(declared) || declared < 22 || declared > maxBytes)
    throw new Error('ZIP requires Content-Length between 22 bytes and 256 MiB');
  await mkdir(directory, {recursive: true, mode: 0o700});
  const disk = await statfs(directory);
  if (disk.bavail * disk.bsize < declared + 10 * 1024 ** 3)
    throw new Error('Preserve 10 GiB free before receiving a grade package');
  const id = randomUUID(),
    temp = path.join(directory, id + '.partial'),
    target = path.join(directory, id + '.zip');
  const file = await open(temp, 'wx', 0o600),
    hash = createHash('sha256');
  let bytes = 0,
    prefix = Buffer.alloc(0);
  try {
    for await (const chunk of req) {
      bytes += chunk.length;
      if (bytes > declared || bytes > maxBytes) throw new Error('Package exceeds declared size');
      if (prefix.length < 4) prefix = Buffer.concat([prefix, chunk.subarray(0, 4 - prefix.length)]);
      hash.update(chunk);
      await file.writeFile(chunk);
    }
    if (bytes !== declared) throw new Error('Incomplete package upload');
    if (prefix.toString('hex') !== '504b0304') throw new Error('Expected a nonempty ZIP archive');
    await file.sync();
    await file.close();
    await rename(temp, target);
    const receipt = {
      version: 1,
      id,
      bytes,
      sha256: hash.digest('hex'),
      receivedAt: new Date().toISOString(),
      status: 'awaiting-checksum-and-content-review',
      published: false,
    };
    await writeFile(path.join(directory, id + '.json'), JSON.stringify(receipt, null, 2) + '\n', {
      flag: 'wx',
      mode: 0o600,
    });
    return receipt;
  } catch (error) {
    await file.close().catch(() => {});
    await rm(temp, {force: true});
    await rm(target, {force: true});
    throw error;
  }
}
export async function gradeIntakeRoute({req, res, url, directory, authorize, json, token}) {
  if (!directory || url.pathname !== '/api/grading/intake') return false;
  if (req.method === 'GET') {
    json(res, 200, {
      ok: true,
      token,
      maxBytes: maxGradePackageBytes,
      status: 'uploads-require-review',
    });
    return true;
  }
  if (req.method !== 'POST') {
    json(res, 405, {ok: false, error: 'Use GET or POST'});
    return true;
  }
  authorize(req);
  json(res, 201, {ok: true, receipt: await receiveGradePackage(req, directory)});
  return true;
}
