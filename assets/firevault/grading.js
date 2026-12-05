const form = document.getElementById('grade-upload'),
  status = document.getElementById('grade-status'),
  button = document.getElementById('grade-submit');
form.onsubmit = async (event) => {
  event.preventDefault();
  const file = document.getElementById('grade-file').files[0];
  if (!file) return;
  button.disabled = true;
  try {
    status.textContent = 'Preparing upload…';
    const response = await fetch('/api/grading/intake'),
      config = await response.json();
    if (!response.ok || !config.ok) throw new Error(config.error || 'Upload service unavailable');
    if (file.size > config.maxBytes) throw new Error('Package exceeds 256 MiB');
    await new Promise((resolve, reject) => {
      const request = new XMLHttpRequest();
      request.open('POST', '/api/grading/intake');
      request.setRequestHeader('Content-Type', 'application/zip');
      request.setRequestHeader('X-FireVault-Token', config.token);
      request.timeout = 600000;
      request.upload.onprogress = (e) => {
        status.textContent = e.lengthComputable
          ? `Uploading ${Math.round((e.loaded / e.total) * 100)}%…`
          : 'Uploading…';
      };
      request.onerror = () =>
        reject(new Error('Network error; check the connection before retrying'));
      request.ontimeout = () =>
        reject(new Error('Upload timed out; verify receipt before retrying'));
      request.onload = () => {
        try {
          const data = JSON.parse(request.responseText);
          if (request.status !== 201 || !data.ok) throw new Error(data.error || 'Upload failed');
          status.textContent = `Received ${data.receipt.id}. SHA-256: ${data.receipt.sha256}. Awaiting checksum and content review; not published.`;
          resolve();
        } catch (error) {
          reject(error);
        }
      };
      request.send(file);
    });
  } catch (error) {
    status.textContent = error.message;
  } finally {
    button.disabled = false;
  }
};
