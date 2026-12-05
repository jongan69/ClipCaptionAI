import {serviceOrigin} from './lib-firevault-deployment.mjs';
export function destinationSummary(kind, data) {
  const clean = (value) => (typeof value === 'string' ? value.slice(0, 240) : null);
  if (kind === 'meta')
    return ['instagram', 'facebook'].map((platform) => ({
      platform,
      connected: data.connections?.[platform]?.configured === true,
      account: clean(data.connections?.[platform]?.name),
      enabled: data.settings?.[platform]?.enabled === true,
      blocker: data.browserSession?.[platform]?.expired
        ? 'Saved session expired.'
        : clean(data.runtime?.error),
    }));
  if (kind === 'tiktok')
    return [
      {
        platform: kind,
        connected: data.settings?.sessionValid === true,
        account: null,
        enabled: data.settings?.paused === false,
        blocker: data.settings?.paused ? 'TikTok posting is paused.' : null,
      },
    ];
  return [
    {
      platform: kind,
      connected: data.configured === true,
      account: clean(kind === 'youtube' ? data.runtime?.channel?.title : data.settings?.account),
      enabled: data.settings?.enabled === true,
      blocker: clean(data.runtime?.error),
    },
  ];
}
export function createDestinationStatus({origin, fetcher = fetch} = {}) {
  origin = serviceOrigin(origin, 'VM origin');
  let pending = null,
    cached = null,
    checked = 0;
  async function refresh() {
    const sources = [
      ['tiktok', '/api/clips/posting'],
      ['youtube', '/api/youtube'],
      ['meta', '/api/meta'],
      ['x', '/api/x'],
    ];
    const results = await Promise.allSettled(
      sources.map(async ([kind, route]) => {
        const response = await fetcher(origin + route, {
          redirect: 'error',
          signal: AbortSignal.timeout(15000),
        });
        if (!response.ok) throw new Error('Destination status unavailable.');
        const data = await response.json();
        if (!data.ok) throw new Error('Destination status unavailable.');
        return destinationSummary(kind, data).map((row) => ({...row, known: true}));
      }),
    );
    const destinations = results.flatMap((result, index) =>
      result.status === 'fulfilled'
        ? result.value
        : (sources[index][0] === 'meta' ? ['instagram', 'facebook'] : [sources[index][0]]).map(
            (platform) => ({
              platform,
              connected: null,
              enabled: null,
              account: null,
              known: false,
              blocker: 'VM status unavailable. Retry later.',
            }),
          ),
    );
    cached = {
      ok: true,
      checkedAt: new Date().toISOString(),
      destinations,
      submissionSupported: false,
      message:
        'Library publishing handoff is not connected yet. Configuration is not verified publishing readiness.',
    };
    checked = Date.now();
    return cached;
  }
  return {
    read: async () => {
      if (cached && Date.now() - checked < 30000) return cached;
      if (!pending)
        pending = refresh().finally(() => {
          pending = null;
        });
      return pending;
    },
  };
}
