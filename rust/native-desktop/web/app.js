"use strict";

const source = document.querySelector("#source");
const editor = document.querySelector("#editor");
const video = document.querySelector("#preview");
const start = document.querySelector("#start");
const end = document.querySelector("#end");
const role = document.querySelector("#role");
const markIn = document.querySelector("#mark-in");
const markOut = document.querySelector("#mark-out");
const exportButton = document.querySelector("#export");
const download = document.querySelector("#download");
const status = document.querySelector("#status");
let previewUrl;
let downloadUrl;

function clearDownload() {
  if (downloadUrl) URL.revokeObjectURL(downloadUrl);
  downloadUrl = undefined;
  download.removeAttribute("href");
  download.hidden = true;
}

function setBusy(busy) {
  for (const control of [source, start, end, role, markIn, markOut, exportButton]) {
    control.disabled = busy;
  }
}

source.addEventListener("change", () => {
  const file = source.files[0];
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  clearDownload();
  video.removeAttribute("src");
  previewUrl = undefined;
  editor.hidden = true;
  status.textContent = "";
  if (!file) return;

  if (!file.name.toLowerCase().endsWith(".mp4")) {
    status.textContent = "Choose an MP4 file.";
    return;
  }

  start.value = "0";
  end.value = "";
  editor.hidden = false;
  exportButton.disabled = true;
  previewUrl = URL.createObjectURL(file);
  video.src = previewUrl;
});

video.addEventListener("loadedmetadata", () => {
  if (!Number.isFinite(video.duration)) return;
  start.max = end.max = String(video.duration);
  end.value = String(Math.floor(Math.min(video.duration, 30) * 1000) / 1000);
  exportButton.disabled = false;
});

video.addEventListener("error", () => {
  if (previewUrl) status.textContent = "This browser could not preview the selected MP4.";
});

markIn.addEventListener("click", () => { start.value = video.currentTime.toFixed(3); });
markOut.addEventListener("click", () => { end.value = video.currentTime.toFixed(3); });

exportButton.addEventListener("click", async () => {
  const file = source.files[0];
  if (!file) return;
  const startMs = Math.round(start.valueAsNumber * 1000);
  const endMs = Math.round(end.valueAsNumber * 1000);
  if (!Number.isSafeInteger(startMs) || !Number.isSafeInteger(endMs)
      || startMs < 0 || endMs <= startMs || endMs - startMs > 180000
      || endMs > Math.round(video.duration * 1000)) {
    status.textContent = "Choose an ordered range within the video, up to three minutes.";
    return;
  }
  clearDownload();
  setBusy(true);
  status.textContent = "Exporting the selected range…";
  const params = new URLSearchParams({ start_ms: String(startMs), end_ms: String(endMs), role: role.value });
  try {
    const response = await fetch(`/api/export?${params}`, {
      method: "POST",
      headers: { "Content-Type": "video/mp4" },
      body: file
    });
    if (!response.ok) throw new Error((await response.text()).slice(0, 300) || "Export failed.");
    downloadUrl = URL.createObjectURL(await response.blob());
    download.href = downloadUrl;
    download.download = `${file.name.slice(0, -4)}-${role.value}.mp4`;
    download.hidden = false;
    download.focus();
    status.textContent = "Export ready.";
  } catch (error) {
    status.textContent = error instanceof Error ? error.message : "Export failed.";
  } finally {
    setBusy(false);
  }
});
