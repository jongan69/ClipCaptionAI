# FireVault current-content collection

The owner's active collection starts September 1, 2026. Browsing defaults to
current team footage and usable edits. Backup/cold-storage trees, editing support,
known unrelated streamers, working outputs and unidentified VM clips stay out of
that collection. The archive filter restores non-destructive search access.
Original media, identities, reviews and publication records are not rewritten.

`library-policy.json` in the private FireVault state directory holds the cutoff,
explicit asset exclusions and identity-bound embedded-date observations. Filesystem
modification time is only a fallback; a recent copy date cannot prove recent filming.
Undated media stays preserved. Embedded media dates can also reflect camera clock
or encoding settings and must not independently authorize deletion.

`/Volumes/Storage` is an archive destination, excluded from device indexing and
camera auto-import, including its saved offline catalog. This prevents archived
videos being re-imported into FireVault. Other camera cards remain discoverable.
Browser and MCP search accept `includeArchive:true` for retained archived media;
this is a visibility policy, not an access-control boundary.

Before cleanup, preserve the original dirty source tree and private state. For
cross-volume moves, copy, verify every regular file with SHA-256 and symlink targets,
then recheck the source identity and complete inventory before removing originals.
A copied archive is not an independent backup after the source has been removed.
Keep project dependencies and retention/recovery records intact. Never recursively
purge source trees merely from a browse-policy classification.

Manual qualification: isolated HTTP fixture returned only current content by
default and restored archived entries on explicit request. Live LAN checks confirmed
Storage disappeared from discovery and automatic import. Browser review/filter
controls rendered correctly. Regression source added; project tests remain paused.

Operational qualification boundaries:
- The date audit is a snapshot; newly indexed footage without embedded-date
  evidence remains date-uncertain. This visibility policy never authorizes removal.
- Physical relocation of mixed old software backups and editing assets is not
  complete. Preserve them until capacity, dependencies and copy hashes reconcile.
- Browser/HTTP archive access is live. Existing MCP clients must reconnect to
  obtain the extended search schema; an old cached tool schema lacks the filters.
- Production posting remains VM-owned. A queued approval is not a public receipt,
  and stored historical visibility is not a fresh provider observation.
