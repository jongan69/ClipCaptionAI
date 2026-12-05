import {serviceOrigin} from './lib-firevault-deployment.mjs';
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {reviewPerformers} from './lib-firevault-performers.mjs';

export function learningInput(clips, metrics, now) {
  const project = (row) => ({
    variant: row.variant,
    measured: row.measured,
    medianViews: row.medianViews,
  });
  return {
    account: clips.autoPostAccount,
    now,
    experiments: [
      {
        name: metrics.headlineTest.experiment,
        enabled: metrics.headlineTest.enabled,
        checkedAt: metrics.headlineTest.checkedAt,
        error: metrics.headlineTest.error,
        targetPerGroup: metrics.headlineTest.targetPerGroup,
        measurementHours: 24,
        groups: metrics.headlineTest.groups.map(project),
      },
      {
        name: 'setup-quote-v1',
        enabled: metrics.formatTest.enabled,
        checkedAt: metrics.formatTest.checkedAt || null,
        error: metrics.runtime?.metricsError ?? null,
        targetPerGroup: metrics.formatTest.targetPerGroup,
        measurementHours: 72,
        groups: metrics.formatTest.groups
          .filter((r) => ['setup-quote', 'reaction-only'].includes(r.variant))
          .map(project),
      },
    ],
  };
}
export function runLearning(
  input,
  binary = fileURLToPath(
    new URL('../rust/firevault/target/release/firevault-learning', import.meta.url),
  ),
) {
  return new Promise((resolve, reject) => {
    const child = spawn(binary, [], {stdio: ['pipe', 'pipe', 'pipe']});
    let output = '',
      failure = '',
      oversized = false;
    const timer = setTimeout(() => {
      failure = 'Rust learning report timed out.';
      child.kill();
    }, 10000);
    child.on('error', (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.stdout.on('data', (data) => {
      if (oversized) return;
      output += data;
      if (output.length > 65536) {
        oversized = true;
        failure = 'Learning report exceeded its limit.';
        child.kill();
      }
    });
    child.stderr.on('data', (data) => {
      failure = (failure + data).slice(-1000);
    });
    child.stdin.on('error', (error) => {
      failure = error.message;
    });
    child.on('close', (code) => {
      clearTimeout(timer);
      if (code !== 0 || oversized) {
        reject(new Error(failure || 'Rust learning report failed.'));
        return;
      }
      try {
        resolve(JSON.parse(output));
      } catch (error) {
        reject(error);
      }
    });
    child.stdin.end(JSON.stringify(input));
  });
}
export function createLearningStatus({
  origin,
  fetcher = fetch,
  runner = runLearning,
  now = Date.now,
} = {}) {
  origin = serviceOrigin(origin, 'VM origin');
  let cached = null,
    pending = null;
  async function refresh() {
    const rows = await Promise.all(
      ['/api/clips', '/api/youtube'].map(async (route) => {
        const response = await fetcher(origin + route, {
          signal: AbortSignal.timeout(20000),
          redirect: 'error',
        });
        const data = await response.json();
        if (!response.ok || !data.ok) throw new Error('VM performance data unavailable.');
        return data;
      }),
    );
    const report = {
      ...(await runner(learningInput(rows[0], rows[1], now()))),
      performers: reviewPerformers(rows[0], rows[1], origin),
    };
    cached = {at: now(), report};
    return report;
  }
  return async () => {
    if (cached && now() - cached.at < 60000) return cached.report;
    if (!pending)
      pending = refresh().finally(() => {
        pending = null;
      });
    return pending;
  };
}
