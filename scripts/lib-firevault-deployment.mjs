import {readFile} from 'node:fs/promises';
import path from 'node:path';

export function serviceOrigin(value, name = 'Service origin', httpsOnly = false) {
  let url;
  try {
    url = new URL(value);
  } catch {
    throw new Error(`${name} must be configured as an absolute URL.`);
  }
  if (
    !(httpsOnly ? ['https:'] : ['https:', 'http:']).includes(url.protocol) ||
    url.username ||
    url.password ||
    url.pathname !== '/' ||
    url.search ||
    url.hash
  )
    throw new Error(`${name} must be an origin without credentials, path, query or fragment.`);
  return url.origin;
}
export function deploymentConfig(input) {
  if (input.version !== 1) throw new Error('Unsupported FireVault deployment configuration.');
  const list = (key) => {
    const values = input[key];
    if (!Array.isArray(values) || values.some((v) => typeof v !== 'string' || !v.trim()))
      throw new Error(`Configure ${key} as an array of nonempty strings.`);
    return values;
  };
  const folders = list('folders');
  if (!folders.length || folders.some((v) => path.isAbsolute(v) || v.split(/[\\/]/).includes('..')))
    throw new Error('Catalog folders must be relative and stay within the archive.');
  const excludedRoots = list('excludedRoots');
  if (excludedRoots.some((v) => !path.isAbsolute(v)))
    throw new Error('Excluded roots must be absolute.');
  const aliases = list('localAliases');
  if (aliases.some((v) => !/^[a-z0-9][a-z0-9.-]*$/i.test(v)))
    throw new Error('Invalid local alias.');
  const account = input.expectedPostAccount?.replace(/^@/, '');
  if (!/^[a-z0-9_.]{1,64}$/i.test(account || ''))
    throw new Error('Configure expectedPostAccount explicitly.');
  const vmSourceAssetIds = input.vmSourceAssetIds ?? [];
  if (
    !Array.isArray(vmSourceAssetIds) ||
    vmSourceAssetIds.some((id) => typeof id !== 'string' || !id)
  )
    throw new Error('vmSourceAssetIds must contain explicit catalog asset IDs.');
  return {
    version: 1,
    vmSourceAssetIds,
    vmOrigin: serviceOrigin(input.vmOrigin, 'VM origin', true),
    expectedPostAccount: account,
    folders,
    excludedRoots,
    localAliases: aliases,
  };
}
export async function readDeployment(file) {
  try {
    return deploymentConfig(JSON.parse(await readFile(file, 'utf8')));
  } catch (error) {
    if (error.code === 'ENOENT')
      throw new Error(`Configure FireVault deployment first: ${file}`, {cause: error});
    throw error;
  }
}
