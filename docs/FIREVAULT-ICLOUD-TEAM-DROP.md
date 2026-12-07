# iCloud Drive team drop

**Desired user experience:** accept an invitation once. On iPhone, record
normally, then use Share → Save to Files and choose the invited iCloud Drive
drop folder. Files already elsewhere in a contributor’s iCloud Drive or Photos
library are not shared. The paired host watches the drop and FireVault can
verify, index and process accepted items. Do not promise instant delivery:
Apple has to sync the item, the paired Mac must be online, and large transfers
may wait behind active archive work.

## Set up a team pilot

1. In Finder on the paired Mac, create a folder in iCloud Drive. Share it with
   **Only invited people**, permission **Can make changes**, and turn off
   participant invitations where available. Invite known Apple Account
   addresses only. Use a separate folder per contributor for isolated drop
   rights; one editable team folder lets contributors edit other members'
   source files. Do not publish an anyone-with-the-link folder.
2. Each contributor accepts once and saves one non-sensitive photo or short
   video to the folder. Do not use Shared Albums as the archive original path.
   Copy rather than move a unique source out of the contributor's library.
3. Confirm the folder is visible on the paired Mac through iCloud Drive.
   Confirm the archive volume UUID and service origin. Run a metadata-only
   plan first with the shared intake script:

   ```sh
   bun scripts/firevault-sony-intake.mjs --source icloud-drive \
     --inbox "$SHARED_FOLDER" --imports "$ARCHIVE_IMPORTS"
   ```

4. Run one apply tick with `sh tools/firevault-icloud-drop/run-once.sh
"$BUN_PATH" "$SHARED_FOLDER" "$ARCHIVE_IMPORTS" "$ARCHIVE_UUID" "$FIREVAULT_ORIGIN"`.
   Verify the digest against the contributor's source when available, playback,
   exact receipt, metadata present in the original and companion, and no repeat
   on a second tick. Still-image processing remains behind the image catalog
   gate. The CLI never deletes or moves the cloud original.
5. Only after the device and known contributor pilot passes, generate a
   per-user launchd job with the same arguments, RunAtLoad, and a bounded
   StartInterval (for example 30 seconds). Keep one job per paired workspace
   and serialize intake. Log private status with rotation, not tokens or file
   contents. Disable that job to stop new intake without undoing verified media.
   This repo does not install or enable any live launch job by default.

The adapter can read an ordinary settled photo or movie and retain a
same-stem XMP or JSON sidecar verbatim. It does not invent capture data not
present in the source or infer contributor identity from filenames. Unsupported
or ambiguous companion pairs are held for manual review. Apple Photos Picker
and iCloud Drive sharing are different flows.

For a distributable service, store approved workspace/source mappings
outside the repository, pair a signed Mac agent, report actual arrivals
and pauses, and route accepted files into the common restart-safe queue.
Scope access by workspace. When no Mac can be paired, offer the service's
own authenticated/resumable uploader rather than scraping iCloud accounts.
