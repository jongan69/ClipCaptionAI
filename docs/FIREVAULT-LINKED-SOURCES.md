# FireVault linked-source onboarding

Status: source capability model plus local selected-file pilots. Not a shipping
or always-on integration. Track provider work in FireVault #63.

## User flow

Open **Link sources**, choose a provider or device, grant only the required
access, and select a folder or items where applicable. The connection screen
must immediately show the real mode, reachable device, whether imports are
queued, and the last verified receipt. After setup, eligible sources should
sync in the background; item-picker sources automate processing only after
the person selects items. Unlink pauses future imports but retains accepted
files. Never propagate deletes back to a provider.

| Source                        | User grant                                                        | Behind the scenes                                                                                                                                           |
| ----------------------------- | ----------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Sony Creators’ Cloud          | Sony camera link and approved Drive destination                   | Sony sends new eligible files to the designated folder; FireVault watches that folder. Start with one empty spare card with one 4K clip, not a loaded card. |
| Google Drive                  | OAuth and one deliberately chosen import folder                   | Enumerate allowed files, resume from the provider changes cursor, reconcile invalid cursors without double imports. No unrelated folders.                   |
| Google Photos                 | Google Photos Picker OAuth; explicitly select photos/videos       | Import the selected batch, then stop. The public Library API is not a background sync of an existing personal library.                                      |
| Apple Photos / iCloud Photos  | Apple system picker on a device with the intended Photos library  | Stage only the chosen file from the OS. A picker rendition isn’t necessarily the standalone camera original. Do not require a complete iCloud download.     |
| iCloud Drive                  | Authorize one folder through the installed Apple-device connector | Watch only the scoped local folder; hydrate files on demand, preserve underlying originals. This is not iCloud Photos.                                      |
| Camera card or watched folder | Confirm device/directory once                                     | Identify the approved device, ingest settled files one at a time, preserve recoverable companions, never write to source.                                   |

The static capability registry is separate from connection state. A compatible
provider, open picker, OAuth success, or mounted device is not proof of import.
Do not let the product offer scheduled library polling for either Photos picker.

## One durable intake pipeline

- Each connection belongs to a workspace and owns an opaque provider account
  identifier, grant scope, revocation state, cursor/checkpoint, and device
  pairing when required. Store tokens server-side or in the device Keychain;
  secrets never go in a receipt, URL, Git, client log, or catalog. All local
  file paths remain scoped to the paired device.
- The provider adapters discover or receive selected items, then hand off
  a stable remote ID, provider revision, byte count when known, media kind,
  capture lineage, and any verified companion identifiers. They never add a
  catalog item directly. Pickers must distinguish unmodified originals from
  downloaded provider renditions whose equivalence is unknown.
- Enqueue by workspace + connection + source ID + revision. Stream to private
  staging, verify the received byte count and SHA-256, then admit one immutable
  workspace-owned asset. Preserve separate source observations when two
  providers deliver identical bytes. Never deduplicate across workspaces.
- Keep a durable lease and checkpoint. Incomplete inputs, offline devices,
  exhausted storage, expired OAuth, and required selection are visible pause
  states. Reconnect must not restart all discovery or create a second asset.
  Never delete staging or accept a substitute rendition just to clear an error.
- Dispatch photos, video, and metadata companions explicitly by kind. Preserve
  Live Photo pairs atomically rather than splitting or silently ignoring the
  movie. Preserve provided XML/XMP/JSON evidence without inferring missing
  camera settings or treating a modified time as a capture date.
- FireVault owns the original and processing receipts. For a hosted workspace,
  introduce a verified private object-store destination behind the same contract.
  Default local installations keep media on the nominated archive. For either
  deployment, cloud processing, sharing and social publication are different
  permissions and never happen automatically merely because a source linked.

## Rollout

1. Verify native Apple picker display and a real selected photo/movie on a Mac
   with Photos access; verify one official Google Picker receipt per media kind.
2. Turn the Sony and chosen-folder flows into one tested, durable connector
   with cursor recovery, bounded resume, archive-volume pinning, and reconnect.
   Replace the pilot's total-folder limit with bounded work per tick and steady
   progress even with a deep inbox. Do not enable an unattended pilot as-is.
3. Route to media-type-specific previews and processing, with acceptance
   coverage for two workspaces, repeated syncs, revocation, conflicting file
   versions, cloud/local location, and restart recovery.
4. Bind onboarding and status to those exercised connectors; hide unverified
   capabilities. Distribute a signed/notarized Mac connector and separately
   qualify Windows/cloud entry points. Do not hardcode a developer directory,
   personal Google account, local host name, or disk identifier in distribution.

The native macOS picker prototype lives in `tools/firevault-apple-photos`.
It starts without broad Photos permissions, copies the OS-selected file to the
private pilot staging directory, and requests the current encoding without
claiming unmodified original bytes. The importer source ID is
`apple-photos-picker`. This tool does not upload anything or enable iCloud.

### Restart-safe queue pilot

`scripts/lib-firevault-intake-queue.mjs` is the internal Bun/SQLite queue for
the next host integration. It is not an HTTP endpoint or a live worker.
Open it in a single-owner, canonical 0700 application-state directory, not
on a synced folder or SMB mount. Back up through SQLite's supported backup
procedure; do not copy only the active main file.

1. After the authenticated host validates the actual account/device grant,
   link the workspace/connection. The queue does not perform sign-in. The
   adapter should encode unsupported opaque IDs or revisions as stable digests
   before enqueue; it supplies the transport byte length and, if available,
   the source's exact expected SHA-256.
2. Enqueue the source's item identity and revision. Identical repeats return
   the existing job; conflicting metadata for the same revision are held as
   an error. An unrelated workspace cannot see or claim the job.
3. Claim a bounded lease and stream to verified staging. Renew during long
   transfers. Before committing a result, the host must verify the bytes
   and the exact workspace grant; a failed completion means the claim no
   longer owns the job. The archive writer needs a deterministic receipt to
   reconcile after a crash between file commit and queue completion, rather
   than creating another archive copy.
4. Retry transient failures with backoff; the fifth failure or lease expiry
   goes to review. Reopening the queue leaves claims intact until they expire.
   Revoking a grant fences off old queued and active attempts without erasing
   verified receipts. Relinking creates a new connection generation.

Before wiring a worker: qualify crash recovery across enqueue/stage/commit,
two simultaneous workers, bounded transfer and disk behavior, revoked-grant
interruption, and mature provider cursor recovery. This pilot does not
activate account linking, cloud copies, or publication.
