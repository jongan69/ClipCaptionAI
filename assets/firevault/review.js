(() => {
  const el = (id) => document.getElementById(id);
  let current = null,
    serial = 0;
  async function request(url, options) {
    const response = await fetch(url, options);
    const data = await response.json();
    if (!response.ok || !data.ok) throw new Error(data.error || 'Review unavailable.');
    return data;
  }
  document.addEventListener('firevault:asset', async (event) => {
    const turn = ++serial;
    current = null;
    el('saveReview').disabled = true;
    el('reviewStatus').textContent = 'Loading saved review…';
    el('shareAsset').href = `/?asset=${encodeURIComponent(event.detail.id)}`;
    try {
      const {asset} = await request(`/api/assets/${encodeURIComponent(event.detail.id)}`);
      if (turn !== serial) return;
      if (!asset.review) throw new Error('Review service unavailable.');
      current = asset;
      el('mediaRole').value = asset.review.role;
      el('reviewDecision').value = asset.review.stale ? 'unreviewed' : asset.review.decision;
      el('reviewNotes').value = asset.review.notes;
      el('reviewStatus').textContent = asset.review.stale
        ? 'Source changed. Previous notes retained; review this version again.'
        : 'Changes are saved only when you press Save review.';
      el('saveReview').disabled = false;
    } catch (error) {
      if (turn === serial) el('reviewStatus').textContent = error.message;
    }
  });
  el('reviewForm').onsubmit = async (event) => {
    event.preventDefault();
    if (!current) return;
    const turn = serial,
      asset = current;
    const input = {
      id: asset.id,
      identity: asset.identity,
      revision: asset.review.revision,
      role: el('mediaRole').value,
      decision: el('reviewDecision').value,
      notes: el('reviewNotes').value,
    };
    el('saveReview').disabled = true;
    try {
      const session = await request('/api/library?offset=0');
      const result = await request('/api/review', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          'X-FireVault-Token': session.token,
        },
        body: JSON.stringify(input),
      });
      if (turn !== serial) return;
      current = result.asset;
      el('reviewStatus').textContent =
        'Review saved. Other devices can see your decision and notes.';
      document.dispatchEvent(new Event('firevault:review-saved'));
    } catch (error) {
      if (turn === serial) el('reviewStatus').textContent = error.message;
    } finally {
      if (turn === serial) el('saveReview').disabled = false;
    }
  };
})();
