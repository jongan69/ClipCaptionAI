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
test('selects routes enforce tokens and MCP preserves category and correction parameters', async (t) => {
  const hosts = new Set(),
    calls = [];
  const server = createFireVaultServer({
    hosts,
    uiRoot: new URL('../assets/firevault/', import.meta.url).pathname,
    catalog: {all: () => []},
    generations: {list: () => []},
    purposes: {
      read: async (input) => {
        calls.push(input);
        return {items: [], categories: ['dialogue']};
      },
      update: async (input) => {
        calls.push(input);
        return input;
      },
    },
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  t.after(() => new Promise((r) => server.close(r)));
  const base = 'http://127.0.0.1:' + server.address().port;
  hosts.add(new URL(base).host);
  assert.equal((await fetch(base + '/selects.html')).status, 200);
  const untrusted = await fetch(base + '/api/selects', {
    method: 'POST',
    headers: {'Content-Type': 'application/json'},
    body: '{}',
  });
  assert.equal(untrusted.status, 400);
  const agent = createFireVaultAgent({base});
  await agent.call('selects_search', {category: 'comedy', query: 'rave', includeAvoided: true});
  assert.equal(calls.at(-1).category, 'comedy');
  assert.equal(calls.at(-1).query, 'rave');
  assert.equal(calls.at(-1).includeAvoided, true);
  await agent.call('selects_update', {
    id: 'example',
    revision: 0,
    categories: ['comedy'],
    preference: 'preferred',
    notes: 'Reviewed',
  });
  assert.equal(calls.at(-1).preference, 'preferred');
});

test('source search MCP preserves filters and context writes require authorization', async (t) => {
  const calls = [],
    hosts = new Set();
  const server = createFireVaultServer({
    hosts,
    uiRoot: new URL('../assets/firevault/', import.meta.url).pathname,
    catalog: {all: () => []},
    generations: {list: () => []},
    sourceContext: {
      search: async (input) => {
        calls.push(input);
        return {items: []};
      },
      update: async (input) => {
        calls.push(input);
        return input;
      },
    },
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  t.after(() => new Promise((r) => server.close(r)));
  const base = 'http://127.0.0.1:' + server.address().port;
  hosts.add(new URL(base).host);
  assert.equal((await fetch(base + '/search.html')).status, 200);
  assert.equal(
    (
      await fetch(base + '/api/footage-search', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: '{}',
      })
    ).status,
    400,
  );
  const agent = createFireVaultAgent({base});
  await agent.call('footage_search', {query: 'Fyjude Rave', corrections: 'open', offset: 30});
  assert.deepEqual(calls.at(-1), {query: 'Fyjude Rave', corrections: 'open', offset: 30});
  await agent.call('footage_context_update', {
    assetId: 'a',
    identity: 'revision',
    revision: 0,
    episode: '',
    event: '',
    people: [],
    tags: [],
    notes: '',
    correction: 'Check timing',
    status: 'open',
  });
  assert.equal(calls.at(-1).status, 'open');
});
