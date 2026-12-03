async function updateYouTubeStatus() {
  const node = document.getElementById('youtubeStatus');
  try {
    const response = await fetch('/api/youtube');
    const data = await response.json();
    if (!response.ok || !data.ok) throw new Error(data.error || 'YouTube status unavailable.');
    const blocked = data.videos.filter((video) => video.status === 'needs-signin').length;
    const completed = data.videos.filter((video) => video.status === 'completed').length;
    const state =
      blocked && !data.sessionConfigured
        ? 'Sign-in required on the VM'
        : data.settings.enabled
          ? 'Watching channel'
          : 'Paused';
    node.textContent = `${data.settings.title || 'YouTube'} · ${state} · ${completed}/${data.videos.length} videos processed. ${data.settings.message || ''}`;
  } catch (error) {
    node.textContent = `${error.message} Retrying automatically.`;
  }
}
void updateYouTubeStatus();
setInterval(() => {
  if (document.visibilityState === 'visible') void updateYouTubeStatus();
}, 60000);
document.getElementById('youtubeStart').onclick = async () => {
  const button = document.getElementById('youtubeStart');
  button.disabled = true;
  try {
    const library = await (await fetch('/api/library')).json();
    const response = await fetch('/api/youtube/start', {
      method: 'POST',
      headers: {'X-FireVault-Token': library.token},
    });
    const result = await response.json();
    if (!response.ok || !result.ok)
      throw new Error(result.error || 'Could not start YouTube clipping.');
    await updateYouTubeStatus();
  } catch (error) {
    document.getElementById('youtubeStatus').textContent = error.message;
  } finally {
    button.disabled = false;
  }
};
