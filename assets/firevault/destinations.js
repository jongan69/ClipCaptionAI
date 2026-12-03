(() => {
  const button = document.getElementById('refreshDestinations');
  const status = document.getElementById('destinationsStatus');
  const list = document.getElementById('destinationsList');
  button.onclick = async () => {
    button.disabled = true;
    status.textContent = 'Checking VM destination settings…';
    list.replaceChildren();
    try {
      const response = await fetch('/api/destinations');
      const data = await response.json();
      if (!response.ok || !data.ok) throw new Error(data.error || 'Status unavailable.');
      for (const item of data.destinations) {
        const row = document.createElement('li');
        const connection = !item.known
          ? 'Status unknown'
          : item.connected
            ? 'Configured'
            : 'Not connected';
        row.textContent = `${item.platform.toUpperCase()} · ${item.account || 'Account not supplied'} · ${connection} · ${item.enabled === true ? 'VM automatic switch enabled' : item.enabled === false ? 'VM automatic switch off' : 'Switch unknown'}${item.blocker ? ' · ' + item.blocker : ''}`;
        list.append(row);
      }
      status.textContent = `Checked ${new Date(data.checkedAt).toLocaleTimeString()}. ${data.message}`;
    } catch (error) {
      status.textContent = error.message;
    } finally {
      button.disabled = false;
    }
  };
})();
