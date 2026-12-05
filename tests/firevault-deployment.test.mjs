import test from 'node:test';
import assert from 'node:assert/strict';
import {
  deploymentConfig,
  serviceOrigin,
  readDeployment,
} from '../scripts/lib-firevault-deployment.mjs';
const config = {
  version: 1,
  vmOrigin: 'https://studio.example.test:9443',
  expectedPostAccount: '@another_team',
  folders: ['Episodes', 'Incoming'],
  excludedRoots: ['/mnt/cold'],
  localAliases: ['vault.example.test'],
};
test('deployment uses explicit origins, account and archive choices without installation defaults', () => {
  const actual = deploymentConfig(config);
  assert.equal(actual.vmOrigin, config.vmOrigin);
  assert.equal(actual.expectedPostAccount, 'another_team');
  assert.deepEqual(actual.excludedRoots, ['/mnt/cold']);
  assert.equal(serviceOrigin('http://127.0.0.1:9876/'), 'http://127.0.0.1:9876');
});
test('invalid deployment boundaries fail before connection or discovery', async () => {
  for (const value of [
    undefined,
    'ftp://example.test',
    'https://user:pass@example.test',
    'https://example.test/path',
    'https://example.test?token=x',
    'https://example.test#x',
  ])
    assert.throws(() => serviceOrigin(value));
  for (const patch of [
    {version: 2},
    {folders: ['../escape']},
    {folders: ['/absolute']},
    {excludedRoots: ['relative']},
    {localAliases: ['bad:123']},
    {expectedPostAccount: ''},
    {vmOrigin: 'http://vm.example.test'},
    {folders: null},
  ])
    assert.throws(() => deploymentConfig({...config, ...patch}));
  await assert.rejects(
    readDeployment('/nonexistent-firevault-config'),
    /Configure FireVault deployment first/,
  );
});
