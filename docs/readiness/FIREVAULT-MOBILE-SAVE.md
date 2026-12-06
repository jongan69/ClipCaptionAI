# FireVault mobile save and transfer feedback

Scope: every FireVault HTML page loads the shared mobile controls. Inline video
players get Save video and Photos/Gallery instructions. Source links in scene,
sound and select views get Save full video: a time fragment does not trim an
original. Local, generated and VM assets reuse their existing validated routes.
No catalog, credentials, stream-watch, publication or transfer-policy changes.

Downloads use HEAD for availability, then the browser streams the attachment.
Range and HEAD semantics are retained; no full video Blob is allocated in phone
memory. Repeated taps while checking are ignored. A missing file or a timed-out
check produces a dismissible, accessible toast. After handing off, the browser's
download manager owns progress and failure reporting. FireVault does not claim
completion or that Photos received a video. Moving a file into Photos/Gallery
remains an OS action; unsupported originals may need an existing MP4 derivative.
No new transcode jobs, paid APIs or HTTPS/certificate changes are introduced.

Uploads immediately show pending/progress. 100% transferred means validating;
only HTTP 201 produces a success toast and library refresh. Errors remain
retryable. Review saves and accepted generation queues also have toast feedback.
No optimistic completion of media transfers, edits or publishing.

## Verification and rollout

Base: e726c365d89857bbf2a1f30c0f003873acac80ed. Original runtime checkout preserved.

- `node --test tests/firevault.test.mjs tests/firevault-network.test.mjs tests/firevault-cloud-import.test.mjs tests/firevault-mobile-upload.test.mjs`
- JS syntax, targeted ESLint and `git diff --check`.
- Loopback-only synthetic media browser preview: 390×844 and 360×800; no document
  horizontal overflow; one Save video action per viewer; download-request toast,
  dismiss and Photos/Gallery instructions verified. This is not physical iOS or
  Android qualification, nor a receipt of a save to Photos.
- Before rollout: review/merge task PR under normal protection. Deploy HTML,
  mobile.js, mobile.css, upload.js and page registration together with the two
  attachment-header changes. Do not partially copy assets into the live checkout.
- Rollback: revert this bounded change as a unit. No data migrations or deletion.

Physical-device release check: on LAN iPhone Safari and Android Chrome, save a
small compatible MP4 from local, generated and VM views; inspect browser download
completion; open the file and save/import it into Photos/Gallery. Also check a
large original, disconnected source, interrupted upload and portrait/landscape.
Ensure the OS presents a real save option for the actual codec before advertising
one-tap camera-roll support. That capability is not claimed by this change.
