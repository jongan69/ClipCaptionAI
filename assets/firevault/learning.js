(() => {
  const button = document.getElementById('checkLearning');
  const status = document.getElementById('learningStatus');
  const results = document.getElementById('learningResults');
  function showPerformers(performers) {
    if (!performers) {
      const note = document.createElement('p');
      note.textContent = 'Individual edit rankings are not available from this VM version yet.';
      results.append(note);
      return;
    }
    for (const [key, label] of [
      ['at72Hours', 'Top edits at 72–78 hours'],
      ['lifetime', 'Most viewed · lifetime totals'],
    ]) {
      const heading = document.createElement('h3');
      heading.textContent = label;
      results.append(heading);
      const note = document.createElement('p');
      note.textContent = performers[key].length
        ? 'Observed performance, not proof that this editing recipe caused it. Downloads use your connection now.'
        : 'No measured posts available for this window yet.';
      results.append(note);
      const list = document.createElement('ol');
      for (const row of performers[key]) {
        const item = document.createElement('li');
        const text = document.createElement('p');
        text.textContent = `${row.title} · ${row.views.toLocaleString()} views · ${row.format} · measured ${new Date(row.measuredAt).toLocaleString()}${row.stale ? ' · stale metrics' : ''}${row.public ? '' : ' · not currently confirmed public'}`;
        item.append(text);
        for (const [label, href] of [
          ['TikTok', row.url],
          ['Review edit', row.studio],
          ['Download MP4', row.download],
        ]) {
          if (!href) continue;
          const link = document.createElement('a');
          link.textContent = label;
          link.href = href;
          link.target = '_blank';
          link.rel = 'noopener noreferrer';
          item.append(link, document.createTextNode(' · '));
        }
        if (!row.download)
          item.append(document.createTextNode('Original export unavailable in the VM library.'));
        list.append(item);
      }
      results.append(list);
    }
  }
  button.onclick = async () => {
    button.disabled = true;
    status.textContent = 'Loading measured performance…';
    results.replaceChildren();
    try {
      const response = await fetch('/api/learning');
      const data = await response.json();
      if (!response.ok || !data.ok) throw new Error(data.error || 'Performance unavailable.');
      const report = data.report;
      status.textContent = `@${report.account} · ${report.guidance}`;
      showPerformers(report.performers);
      for (const row of report.experiments) {
        const title = document.createElement('h3');
        title.textContent = `${row.experiment.name} · ${row.state.replaceAll('-', ' ')}`;
        results.append(title);
        const list = document.createElement('ul');
        for (const group of row.experiment.groups) {
          const item = document.createElement('li');
          item.textContent = `${group.variant}: ${group.measured}/${row.experiment.targetPerGroup} measured posts · median ${group.medianViews ?? 'unavailable'} views at ${row.experiment.measurementHours} hours`;
          list.append(item);
        }
        results.append(list);
        const checked = document.createElement('p');
        checked.textContent = row.experiment.checkedAt
          ? `Metrics collected ${new Date(row.experiment.checkedAt).toLocaleString()}`
          : 'No metrics collection timestamp available.';
        results.append(checked);
      }
    } catch (error) {
      status.textContent = `Performance unavailable: ${error.message}. Retry when the VM is reachable.`;
    } finally {
      button.disabled = false;
    }
  };
})();
