import test from 'node:test';
import assert from 'node:assert/strict';
import {createFireVaultServer} from '../scripts/lib-firevault-http.mjs';
import {createFireVaultAgent} from '../scripts/lib-firevault-agent.mjs';

test('story routes require same-origin token, expose coverage and work through MCP client', async (t) => {
  const hosts = new Set();
  const calls = [];
  const server = createFireVaultServer({
    hosts,
    uiRoot: new URL('../assets/firevault/', import.meta.url).pathname,
    catalog: {all: () => []},
    generations: {list: () => []},
    frameJobs: {list: () => []},
    stories: {
      list: () => [],
      plan: async (input) => {
        calls.push(input);
        return {id: 'plan', shots: []};
      },
      search: async () => ({candidates: []}),
    },
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  t.after(() => new Promise((r) => server.close(r)));
  const base = 'http://127.0.0.1:' + server.address().port;
  hosts.add(new URL(base).host);
  assert.equal((await fetch(base + '/stories.html')).status, 200);
  const {token} = await (await fetch(base + '/api/stories')).json();
  const send = (headers) =>
    fetch(base + '/api/stories/plan', {
      method: 'POST',
      headers: {'Content-Type': 'application/json', ...headers},
      body: JSON.stringify({prompt: 'DJ story'}),
    });
  assert.equal((await send({})).status, 400);
  assert.equal(
    (await send({'X-FireVault-Token': token, Origin: 'https://evil.invalid'})).status,
    400,
  );
  assert.equal((await send({'X-FireVault-Token': token})).status, 200);
  const agent = createFireVaultAgent({base});
  const result = await agent.call('story_plan', {prompt: 'A show'});
  assert.equal(result.result.id, 'plan');
  assert.equal((await agent.call('coverage_read')).assets, 0);
  assert.equal(calls.length, 2);
});
