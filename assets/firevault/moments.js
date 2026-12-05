import {footageName} from './media-names.js';
import {openMomentEditor} from './moment-editor.js';
import {momentDraftLink} from './moment-handoff.js';
const text = (tag, value) => {
  const node = document.createElement(tag);
  node.textContent = value;
  return node;
};
async function get(url) {
  const r = await fetch(url);
  const data = await r.json();
  if (!r.ok || !data.ok) throw new Error(data.error || 'Request failed');
  return data;
}
async function search() {
  const node = document.getElementById('results');
  node.replaceChildren(text('p', 'Searching…'));
  try {
    const data = await get(
      '/api/moments?q=' + encodeURIComponent(document.getElementById('query').value),
    );
    const c = data.coverage;
    document.getElementById('coverage').textContent =
      `${c.assetsWithFrameSamples} assets sampled · ${c.transcribedAssets} with speech indexed (${c.fullyTranscribedAssets ?? 0} complete) · ${c.indexedMoments} annotated moments · ${c.eligibleAssets} catalog assets. ${c.warning}`;
    node.replaceChildren();
    if (!data.items.length)
      node.append(
        text(
          'p',
          'No indexed match yet. Broaden the keywords or inspect the contact sheets; unindexed footage may still contain the moment.',
        ),
      );
    if (data.items.length > 30)
      node.append(
        text('p', `Showing 30 of ${data.total} matches. Add keywords to narrow the results.`),
      );
    for (const item of data.items.slice(0, 30)) {
      const card = document.createElement('article');
      if (item.preview) {
        const image = document.createElement('img');
        image.src = item.preview;
        image.alt = 'Source frame near this observed moment';
        image.width = 320;
        image.height = 180;
        image.loading = 'lazy';
        card.append(image);
      }
      card.append(
        text(
          'h3',
          `${footageName(item.assetName || item.assetId)} · ${item.start.toFixed(2)}–${item.end.toFixed(2)}s`,
        ),
        text('p', item.summary),
        text(
          'p',
          `${item.confirmed ? 'Editor-confirmed' : item.evidenceKind === 'editor-observation' ? 'Editor note · unconfirmed' : item.evidenceKind === 'transcript' ? 'Machine transcript · unverified' : 'AI suggestion · unconfirmed'} · ${item.storyRole} · ${item.matchReason}`,
        ),
      );
      if (item.speechAnalysis) {
        card.append(text('p', `AI speech summary (unconfirmed): ${item.speechAnalysis.summary}`));
        card.append(text('p', `Supporting transcript: ${item.speechAnalysis.quotes.join(' / ')}`));
      }
      if (item.relevance?.matchedTerms.length)
        card.append(
          text(
            'p',
            `Matched: ${item.relevance.matchedTerms.join(', ')}${item.relevance.unmatchedTerms.length ? ` · Not established: ${item.relevance.unmatchedTerms.join(', ')}` : ''}`,
          ),
        );
      if (item.qualityWarning) card.append(text('p', item.qualityWarning));
      if (item.media) {
        const a = text('a', 'Watch this moment');
        a.href = item.media;
        card.append(a);
        const context = text('a', ' · Watch surrounding context');
        context.href = `/media/${item.assetId}#t=${item.contextStart ?? Math.max(0, item.start - 5)},${item.contextEnd ?? item.end + 5}`;
        card.append(context);
        const draft = text('a', ' · Draft a clip');
        draft.href = momentDraftLink(item);
        card.append(draft);
      } else card.append(text('p', 'Source offline or revision changed.'));
      node.append(card);
    }
  } catch (error) {
    node.replaceChildren(text('p', `Search unavailable: ${error.message}`));
  }
}
async function sheets() {
  try {
    const data = await get('/api/frame-jobs');
    const node = document.getElementById('sheets');
    const expanded = new Set(
      [...node.children]
        .filter((child) => child.querySelector('details')?.open)
        .map((child) => child.dataset.jobId),
    );
    node.replaceChildren();
    for (const job of data.jobs.slice().reverse()) {
      const section = document.createElement('section');
      section.dataset.jobId = job.id;
      const progress = job.phase === 'frames' ? ` · frames ${job.percent}%` : '';
      section.append(
        text('h3', `${job.assetName || job.assetId} · ${job.phase || job.status}${progress}`),
      );
      if (job.report) {
        const img = document.createElement('img');
        img.src = job.report.contactSheet;
        img.alt = 'Chronological frames with exact presentation timecodes';
        img.loading = 'lazy';
        img.style.width = '100%';
        img.width = 1312;
        img.height = Math.ceil(job.report.frames.length / 4) * 214;
        img.style.height = 'auto';
        section.append(img);
        const details = document.createElement('details');
        details.open = expanded.has(job.id);
        details.append(text('summary', 'Exact frames and source timecodes'));
        for (const frame of job.report.frames) {
          const p = document.createElement('p');
          const view = text('a', frame.timecode + ' — source');
          view.href = `/media/${job.assetId}#t=${frame.seconds}`;
          const still = text('a', frame.still ? ' · Full-resolution still' : ' · 320×180 preview');
          still.href = frame.still || frame.preview;
          p.append(view, still);
          const describe = text('button', 'Describe this moment');
          describe.type = 'button';
          describe.onclick = () => openMomentEditor(job, frame, search);
          p.append(describe);
          details.append(p);
        }
        section.append(details);
      } else if (job.error) section.append(text('p', job.error));
      node.append(section);
    }
    const status = await get('/api/indexing');
    document.getElementById('background').textContent =
      `Background indexing: ${status.phase} — ${status.message}` +
      (status.visual
        ? ` · Visual: ${status.visual.phase} — ${status.visual.message} (${status.visual.describedFrames} described, ${status.visual.failedFrames} failed)`
        : '') +
      (status.speechAnalysis
        ? ` · Speech analysis: ${status.speechAnalysis.phase} (${status.speechAnalysis.ready} ready, ${status.speechAnalysis.failed} failed)`
        : '');
  } catch (error) {
    document.getElementById('sheets').append(text('p', error.message));
  }
}
document.getElementById('momentSearch').onsubmit = (event) => {
  event.preventDefault();
  void search();
};
void search();
void sheets();
setInterval(() => {
  if (!document.hidden) void sheets();
}, 15000);
