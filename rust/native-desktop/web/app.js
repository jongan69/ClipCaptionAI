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
const dropZone = document.querySelector("#drop-zone");
const filename = document.querySelector("#filename");
const playhead = document.querySelector("#playhead");
const timecode = document.querySelector("#timecode");
const openLabel = document.querySelector("#open-label");
const editControls = [start, end, role, markIn, markOut, playhead, exportButton];
const MAX_SOURCE_BYTES = 128 * 1024 * 1024;
let selectedFile;
let busy = false;
let ready = false;
let previewUrl;
let downloadUrl;

function clearDownload() {
  if (downloadUrl) URL.revokeObjectURL(downloadUrl);
  downloadUrl = undefined;
  download.removeAttribute("href");
  download.hidden = true;
}

function syncControls() {
  source.disabled = busy;
  openLabel.setAttribute("aria-disabled", String(busy));
  for (const control of editControls) control.disabled = busy || !ready;
}

function openFile(file) {
  if (!file || busy) return;
  if (!file.name.toLowerCase().endsWith(".mp4") || file.size > MAX_SOURCE_BYTES) {
    status.textContent = "Choose an MP4 up to 128 MiB.";
    return;
  }

  video.pause();
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  clearDownload();
  selectedFile = file;
  filename.textContent = file.name;
  filename.title = file.name;
  start.value = "0";
  end.value = "";
  editor.hidden = false;
  dropZone.hidden = true;
  status.textContent = "Reading video…";
  ready = false;
  playhead.value = "0";
  timecode.value = "0:00.000";
  syncControls();
  previewUrl = URL.createObjectURL(file);
  video.src = previewUrl;
}

source.addEventListener("change", () => {
  openFile(source.files[0]);
  source.value = "";
});

document.addEventListener("dragover", (event) => {
  if (!event.dataTransfer.types.includes("Files")) return;
  event.preventDefault();
  event.dataTransfer.dropEffect = busy ? "none" : "copy";
  dropZone.classList.toggle("dragging", !busy);
});
document.addEventListener("dragleave", (event) => {
  if (!event.relatedTarget) dropZone.classList.remove("dragging");
});
document.addEventListener("drop", (event) => {
  if (!event.dataTransfer.files.length) return;
  event.preventDefault();
  dropZone.classList.remove("dragging");
  openFile(event.dataTransfer.files[0]);
});

video.addEventListener("loadedmetadata", () => {
  const durationMs = Math.floor(video.duration * 1000);
  if (!Number.isSafeInteger(durationMs) || durationMs < 1) {
    status.textContent = "This video has no readable duration.";
    return;
  }
  playhead.max = String(durationMs);
  start.max = end.max = String(durationMs / 1000);
  end.value = String(Math.min(durationMs, 30000) / 1000);
  ready = true;
  status.textContent = "";
  syncControls();
});

video.addEventListener("error", () => {
  if (!selectedFile) return;
  ready = false;
  syncControls();
  status.textContent = "This browser could not preview the selected MP4.";
});

function showTime(ms) {
  const minutes = Math.floor(ms / 60000);
  const seconds = ((ms % 60000) / 1000).toFixed(3).padStart(6, "0");
  timecode.value = `${minutes}:${seconds}`;
  playhead.setAttribute("aria-valuetext", `${minutes} minutes ${seconds} seconds`);
}

video.addEventListener("timeupdate", () => {
  if (!ready) return;
  playhead.value = String(Math.round(video.currentTime * 1000));
  showTime(playhead.valueAsNumber);
});
playhead.addEventListener("input", () => {
  video.currentTime = playhead.valueAsNumber / 1000;
  showTime(playhead.valueAsNumber);
});

markIn.addEventListener("click", () => { start.value = video.currentTime.toFixed(3); });
markOut.addEventListener("click", () => { end.value = video.currentTime.toFixed(3); });

exportButton.addEventListener("click", async () => {
  const file = selectedFile;
  if (!file || !ready || busy) return;
  const startMs = Math.round(start.valueAsNumber * 1000);
  const endMs = Math.round(end.valueAsNumber * 1000);
  if (!Number.isSafeInteger(startMs) || !Number.isSafeInteger(endMs)
      || startMs < 0 || endMs <= startMs || endMs - startMs > 180000
      || endMs > Math.round(video.duration * 1000)) {
    status.textContent = "Choose an ordered range within the video, up to three minutes.";
    return;
  }
  clearDownload();
  busy = true;
  syncControls();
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
    download.download = `${file.name.slice(0, -4)}-${role.value === "clip" ? "vertical" : "source"}.mp4`;
    download.hidden = false;
    download.focus();
    status.textContent = "Export ready.";
  } catch (error) {
    status.textContent = error instanceof Error ? error.message : "Export failed.";
  } finally {
    busy = false;
    syncControls();
  }
});
