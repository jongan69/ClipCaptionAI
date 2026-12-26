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

## Responsive follow-up — December 5

Shared CSS now gives selects and action controls 44px minimum height, constrains
filters to their containers, keeps small-phone cards readable in one column,
scales review/search grids with available width, and bounds correction dialogs
and the review viewer to the dynamic viewport. Sticky review headers keep Close
reachable. Long filenames wrap; forms retain readable widths on large displays.
No horizontal overflow is hidden to disguise layout failures.

Verification used the actual HTML pages on a loopback-only server:

- 11 pages × 6 viewports (320×740, 390×844, 768×1024, 1024×768, 1440×900,
  844×390): 66 checks, no document-width overflow or visible selects below 44px.
  This covers page shells and available empty/error states, not every workflow.
- Search populated with 12 synthetic long-filename records: no overflow at all
  six widths. One column on phones, two at 768px, three at 1024px, four at 1440px.
- At 1920px the main content remains 1440px wide; four readable result columns.
- Actual source-context dialog opened and cancelled at 320px and 1920px: fits
  viewport, scrolls vertically, no internal horizontal overflow. No labels saved.
- Portrait video viewer and 844×390 landscape viewer checked; Close remains in
  view. Search button at 320px remains 80.5×46px without splitting its label.
- Formatting and diff checks passed. No JS/backend change in this follow-up;
  the prior 31 focused tests remain the transfer-flow evidence.

Physical devices, software-keyboard resizing, OS text enlargement and every
browser engine remain unverified. Synthetic fixtures contain no private media.
Production rollout is still pending protected PR review.
