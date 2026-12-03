(() => {
  const button = document.getElementById('checkLearning');
  const status = document.getElementById('learningStatus');
  const results = document.getElementById('learningResults');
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
