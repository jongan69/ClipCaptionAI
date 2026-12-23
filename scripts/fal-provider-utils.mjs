import {createHash} from 'node:crypto';
import fs from 'node:fs';

export const isRemoteUrl = (value) => /^https:\/\//i.test(String(value ?? ''));

export const sha256File = (file) =>
  createHash('sha256').update(fs.readFileSync(file)).digest('hex');

export const uploadImageReference = async () => {throw new Error('Remote AI image upload is disabled.');};

export const downloadRemoteFile = async (url, output) => {
  const response = await fetch(url);
  if (!response.ok)
    throw new Error(`Could not download generated media (${response.status}): ${url}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (!bytes.length) throw new Error('Generated media download was empty.');
  fs.writeFileSync(output, bytes);
  return {bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex')};
};
