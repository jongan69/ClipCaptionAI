import test from 'node:test';
import assert from 'node:assert/strict';
import {Client} from '@modelcontextprotocol/sdk/client/index.js';
import {StdioClientTransport} from '@modelcontextprotocol/sdk/client/stdio.js';
import {createFireVaultAgent} from '../scripts/lib-firevault-agent.mjs';

test('agent searches with encoded arguments, omits mutation tokens and rejects unsupported calls', async () => {
  const urls = [];
  const agent = createFireVaultAgent({
    base: 'http://127.0.0.1:8788',
    fetcher: async (url) => {
      urls.push(String(url));
      return Response.json({ok: true, token: 'private-token', items: []});
    },
  });
  const result = await agent.call('library_search', {
    query: 'Mason & Jace',
    scope: 'local',
    offset: 24,
  });
  assert.equal(result.token, undefined);
  assert.match(urls[0], /Mason\+%26\+Jace/);
  await assert.rejects(agent.call('library_search', {offset: -1}), /offset/);
  await assert.rejects(agent.call('library_search', {url: 'https://evil.invalid'}), /Unexpected/);
  await assert.rejects(agent.call('asset_read', {id: '../secret'}), /asset ID/);
  await assert.rejects(agent.call('delete_everything'), /Unsupported/);
});
test('agent mutations obtain CSRF token and retain exact idempotency parameters', async () => {
  const calls = [];
  const agent = createFireVaultAgent({
    base: 'http://127.0.0.1:8788',
    fetcher: async (url, options) => {
      calls.push({url: String(url), ...options});
      return Response.json({ok: true, token: 'csrf'});
    },
  });
  const input = {
    sourceId: 'source',
    prompt: 'first 2 seconds',
    requestId: 'stable',
    plan: {start: 0, end: 2, mute: false},
  };
  await agent.call('edit_create', input);
  assert.equal(calls[1].headers['X-FireVault-Token'], 'csrf');
  assert.deepEqual(JSON.parse(calls[1].body), input);
});
test('official MCP client initializes and discovers FireVault tools over stdio', async (t) => {
  const client = new Client({name: 'firevault-test', version: '1.0.0'});
  const transport = new StdioClientTransport({
    command: process.execPath,
    args: ['scripts/firevault-mcp.mjs'],
    env: {...process.env, FIREVAULT_URL: 'http://127.0.0.1:9876'},
    stderr: 'pipe',
  });
  t.after(() => client.close());
  await client.connect(transport);
  const {tools} = await client.listTools();
  assert.deepEqual(
    tools.map((tool) => tool.name).sort(),
    [
      'asset_read',
      'asset_upload',
      'coverage_read',
      'footage_search',
      'footage_context_update',
      'selects_search',
      'selects_update',
      'story_search',
      'story_plan',
      'story_list',
      'story_revise',
      'story_render',
      'destination_status',
      'edit_create',
      'edit_plan',
      'frame_create',
      'frame_jobs',
      'indexing_status',
      'learning_status',
      'library_search',
      'library_status',
      'moment_search',
      'moment_update',
      'review_update',
      'vm_copy_to_archive',
      'youtube_start',
      'youtube_status',
    ].sort(),
  );
  const result = await client.callTool({name: 'library_search', arguments: {offset: -1}});
  assert.equal(result.isError, true);
});
