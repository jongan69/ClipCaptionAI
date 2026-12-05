import {rankEvidence, transcriptPassages} from './lib-firevault-transcript-search.mjs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {spawn} from 'node:child_process';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {transcriptRanges, nextIndexRange} from './lib-firevault-index-ranges.mjs';
const binary = fileURLToPath(
  new URL('../rust/firevault/target/release/firevault-moments', import.meta.url),
);
function worker(input) {
  return new Promise((resolve, reject) => {
    const child = spawn(binary, [], {stdio: ['pipe', 'pipe', 'pipe']});
    let output = '',
      failure = '';
    const timer = setTimeout(() => child.kill(), 10000);
    child.stdout.on('data', (data) => {
      output += data;
      if (output.length > 8 * 1024 * 1024) child.kill();
    });
    child.stderr.on('data', (data) => {
      failure = (failure + data).slice(-1000);
    });
    child.on('error', (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.stdin.on('error', (error) => {
      failure = error.message;
    });
    child.on('close', (code) => {
      clearTimeout(timer);
      if (code !== 0) return reject(new Error(failure || 'Moment index unavailable'));
      try {
        resolve(JSON.parse(output));
      } catch (error) {
        reject(error);
      }
    });
    child.stdin.end(JSON.stringify(input));
  });
}
export function createMoments({
  stateDirectory,
  catalog,
  probe,
  frameJobs,
  transcriptAnalysis = () => null,
  sourceContext = () => null,
  searchAliases = {},
}) {
  const state = path.join(stateDirectory, 'moments.json');
  let tail = Promise.resolve();
  async function update(moment, action = 'update') {
    const task = tail.then(async () => {
      const {file, asset} = await catalog.resolve(moment.assetId);
      if (reviewIdentity(asset) !== moment.identity)
        throw new Error('Source changed; re-open before annotating');
      const duration = await probe(file);
      const result = await worker({state, action, moment, duration});
      return result;
    });
    tail = task.catch(() => {});
    return task;
  }
  async function search(query = '', {unlimited = false} = {}) {
    const result = await worker({state, action: 'search', query: ''});
    const indexed = catalog.all();
    const byId = new Map(indexed.map((a) => [a.id, a]));
    const jobs = frameJobs.list();
    const rows = result.items.map((moment) => {
      const asset = byId.get(moment.assetId);
      const stale = !asset || reviewIdentity(asset) !== moment.identity;
      const preview = jobs
        .filter(
          (job) =>
            job.assetId === moment.assetId &&
            job.identity === moment.identity &&
            job.status === 'ready',
        )
        .flatMap((job) => job.report.frames)
        .find((frame) => Math.abs(frame.seconds - moment.start) < 0.2)?.preview;
      return {
        ...moment,
        stale,
        available: !stale && !asset.offline,
        assetName: asset?.name ?? null,
        preview: stale || asset.offline ? null : (preview ?? null),
        media: stale || asset.offline ? null : `/media/${asset.id}#t=${moment.start},${moment.end}`,
        matchReason: `${moment.evidenceKind}: summary, tags, people labels, location or story role`,
      };
    });
    const currentJobs = jobs.filter((job) => {
      const asset = byId.get(job.assetId);
      return asset && !asset.offline && reviewIdentity(asset) === job.identity;
    });

    const seenTranscripts = new Set();
    const transcripts = currentJobs
      .filter((job) => job.status === 'ready' && job.report?.transcript?.status === 'ready')
      .flatMap((job) => {
        const asset = byId.get(job.assetId);
        const key = `${job.assetId}:${job.identity}:${job.range?.start ?? 0}:${job.range?.end ?? job.report.duration}`;
        if (seenTranscripts.has(key)) return [];
        seenTranscripts.add(key);
        const repeats = new Map();
        for (const segment of job.report.transcript.segments) {
          const text = segment.text.trim().toLowerCase();
          repeats.set(text, (repeats.get(text) || 0) + 1);
        }
        return transcriptPassages(job.report.transcript.segments, job.report.duration).map(
          (segment) => ({
            assetId: job.assetId,
            identity: job.identity,
            start: segment.start,
            end: segment.end,
            summary: segment.summary,
            contextText: segment.contextText,
            contextStart: segment.contextStart,
            contextEnd: segment.contextEnd,
            transcriptSegments: segment.segments,
            evidenceKind: 'transcript',
            evidenceReference: `/api/frame-jobs#${job.id}`,
            confirmed: false,
            qualityWarning: segment.segments.some(
              (s) => repeats.get(s.text.trim().toLowerCase()) >= 3,
            )
              ? 'Repeated transcript phrase: possible recognition loop. Listen before using.'
              : 'Machine transcript and timing are unverified. Listen before using.',
            storyRole: 'dialogue',
            people: [],
            tags: [],
            location: '',
            available: !asset.offline,
            stale: false,
            media: asset.offline ? null : `/media/${asset.id}#t=${segment.start},${segment.end}`,
            assetName: asset.name,
            matchReason:
              'Locally transcribed speech; names in speech do not confirm who is visible',
          }),
        );
      });
    for (const passage of transcripts) {
      const analysis = transcriptAnalysis(passage.assetId, passage.identity, passage);
      if (analysis) {
        passage.speechAnalysis = analysis;
        passage.contextText += ' ' + analysis.summary;
        passage.tags = analysis.tags;
      }
    }
    const matches = rankEvidence(
      [...rows, ...transcripts].map((row) => {
        const asset = byId.get(row.assetId);
        return {...row, folder: asset?.folder, sourceContext: asset ? sourceContext(asset) : null};
      }),
      query,
      searchAliases,
    );
    return {
      ...result,
      searchMethod:
        'Ranked transcript passages and annotations; contextual lexical matching, not exhaustive semantic understanding',
      items: unlimited ? matches : matches.slice(0, 200),
      total: matches.length,
      coverage: {
        eligibleAssets: indexed.length,
        assetsWithFrameSamples: new Set(
          currentJobs.filter((j) => j.status === 'ready').map((j) => j.assetId),
        ).size,
        pendingFrameJobs: jobs.filter((j) => ['queued', 'running'].includes(j.status)).length,
        failedFrameJobs: jobs.filter((j) => j.status === 'failed').length,
        indexedMoments: result.indexedMoments,
        transcribedAssets: new Set(
          currentJobs.filter((j) => j.report?.transcript?.status === 'ready').map((j) => j.assetId),
        ).size,
        fullyTranscribedAssets: [...new Set(currentJobs.map((job) => job.assetId))].filter((id) => {
          const job = currentJobs.find((item) => item.assetId === id && item.report?.duration);
          return (
            job &&
            nextIndexRange(
              transcriptRanges(currentJobs, id, job.identity, job.report.duration, false),
              job.report.duration,
              1800,
            ) === null
          );
        }).length,
        warning:
          'Unannotated footage is not searched by content. No match does not establish that a moment or person is absent.',
      },
    };
  }
  return {update, search, suggest: (moment) => update(moment, 'suggest')};
}
