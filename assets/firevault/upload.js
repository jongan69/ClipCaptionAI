import {toast} from './mobile.js';
export function bindUpload({token, refresh, meter}) {
  const $ = (id) => document.getElementById(id);
  $('upload').onchange = () => {
    const file = $('upload').files[0];
    if (!file) return;
    if (file.size > 25 * 1000 ** 3) {
      $('uploadStatus').textContent = 'Choose a video up to 25 GB.';
      $('upload').value = '';
      return;
    }
    const xhr = new XMLHttpRequest();
    xhr.open('POST', `/api/uploads?name=${encodeURIComponent(file.name)}`);
    xhr.setRequestHeader('X-FireVault-Token', token());
    xhr.setRequestHeader('Content-Type', 'application/octet-stream');
    $('uploadProgress').hidden = false;
    $('upload').disabled = true;
    meter($('uploadProgress'), 0);
    $('uploadStatus').textContent = `Uploading ${file.name}…`;
    toast('Upload started. Keep this page open until validation finishes.');
    xhr.upload.onprogress = (event) => {
      if (event.lengthComputable) {
        const percent = Math.floor((event.loaded / event.total) * 100);
        meter($('uploadProgress'), percent);
        $('uploadStatus').textContent =
          percent === 100 ? '100% transferred · validating video…' : `Uploading ${percent}%`;
      }
    };
    xhr.onload = () => {
      try {
        const result = JSON.parse(xhr.responseText);
        if (xhr.status !== 201) throw new Error(result.error || 'Upload failed.');
        $('uploadStatus').textContent = 'Upload complete. Video added to the library.';
        toast($('uploadStatus').textContent);
        void refresh();
      } catch (error) {
        $('uploadStatus').textContent = error.message;
        toast(error.message);
      }
    };
    xhr.onerror = () => {
      $('uploadStatus').textContent = 'Upload interrupted. Choose the file again to retry.';
      toast($('uploadStatus').textContent);
    };
    xhr.onloadend = () => {
      $('uploadProgress').hidden = true;
      $('upload').disabled = false;
      $('upload').value = '';
    };
    xhr.send(file);
  };
}
