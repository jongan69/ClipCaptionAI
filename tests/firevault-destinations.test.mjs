import test from 'node:test';
import assert from 'node:assert/strict';
import {
  destinationSummary,
  createDestinationStatus,
} from '../scripts/lib-firevault-destinations.mjs';
test('destination DTO excludes secrets and distinguishes missing connections from disabled ones', () => {
  const result = destinationSummary('meta', {
    connections: {
      instagram: {configured: true, name: 'creator', secret: 'never'},
      facebook: {configured: false},
    },
    settings: {instagram: {enabled: false}},
  });
  assert.equal(result[0].connected, true);
  assert.equal(result[0].enabled, false);
  assert.equal(result[1].connected, false);
  assert.equal(JSON.stringify(result).includes('never'), false);
  assert.match(
    destinationSummary('tiktok', {settings: {paused: true, sessionValid: true}})[0].blocker,
    /paused/,
  );
});
test('one provider failure stays unknown without hiding other accounts or claiming submission readiness', async () => {
  let calls = 0;
  const service = createDestinationStatus({
    origin: 'https://vm.example.test',
    fetcher: async (url) => {
      calls++;
      if (url.endsWith('/meta')) throw new Error('private transport detail');
      return Response.json({ok: true, configured: true, settings: {enabled: true}});
    },
  });
  const first = await service.read(),
    cached = await service.read();
  assert.equal(calls, 4);
  assert.equal(cached.checkedAt, first.checkedAt);
  assert.equal(first.submissionSupported, false);
  assert.equal(first.destinations.find((row) => row.platform === 'facebook').known, false);
  assert.equal(first.destinations.find((row) => row.platform === 'x').connected, true);
  assert.equal(JSON.stringify(first).includes('private transport'), false);
});
