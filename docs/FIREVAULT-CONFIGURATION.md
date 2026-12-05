# FireVault deployment configuration

Installation values belong in private configuration, not shared source. FireVault loads `--config FILE`, defaulting to `deployment.json` inside its state directory. Override the state directory with `--state DIRECTORY` or `FIREVAULT_STATE_DIRECTORY`. Existing CLI `--root`, `--host` and `--port` select the archive and listener. The default port is a documented default, not a fixed destination.

Create the deployment file before startup. Missing or invalid configuration fails before discovery or connection. Example values below are illustrative; substitute the operator-approved destination and account.

```json
{
  "version": 1,
  "vmOrigin": "https://studio.example.com",
  "expectedPostAccount": "your_team_account",
  "vmSourceAssetIds": [],
  "folders": ["Episodes", "Incoming", "FireVault/Uploads", "FireVault/Imports"],
  "excludedRoots": ["/Volumes/YourArchiveOnlyDrive"],
  "localAliases": ["your-vault.local"]
}
```

VM origin accepts HTTPS only and rejects credentials, paths, query strings and fragments. Catalog folders must stay within the archive. Account pinning remains mandatory: discovery must not silently authorize posting to whichever account the VM reports. Changing the account requires an explicit configuration change. The same VM origin feeds catalog, mirroring, upload, destination status, performance data and review/download links.

Aliases are allowed hostnames, not DNS registrations. Configure local DNS/mDNS separately. SMB connection guidance discovers the Mac hostname and uses the actual configured web port. The existing FireVault share name and internal directory schema remain stable for compatibility.

MCP clients must set `FIREVAULT_URL` to their actual FireVault origin; there is no fallback to the developer's LAN address. The Windows qualification helper requires `--origin HTTPS_ORIGIN` or `FIREVAULT_WORKER_URL`, plus the private CA and token file. It retains certificate verification and refuses redirects. It does not discover a host by broadcasting credentials.

## VM source selection

`vmSourceAssetIds` defaults to an empty array. Only selected catalog IDs can begin or resume a source upload to the VM; ingesting a camera card does not replicate it to the VM. Existing verification receipts continue reconciling. Removing a selection holds its partial upload without deleting data. [System ownership](CONTENT-SYSTEM-BOUNDARIES.md) separates this transfer from local/Windows processing and social approval.

## Library policy

The existing private `library-policy.json` retains date exclusions and source-bound corrections. Optional `archiveLocations`, `archiveFolders`, `excludedTerms` and `teamTerms` arrays configure curation. No team filtering occurs without team terms. `searchAliases` maps literal search phrases to canonical terms; `eventHints` maps filename terms to inferred event labels. These are explicit installation choices, not identity recognition. `deployment.json.excludedRoots` excludes entire devices; `.firevault-archive-only` markers remain supported. No setting authorizes deletion.

## Existing-installation migration

Before restart, create deployment.json with the installation's existing archive folders, VM origin, account pin, excluded drives and aliases. Back up library-policy.json privately, then move its former installation-specific archive/team rules into the arrays above. This installation was migrated without changing original media or receipts. Keep the private files outside Git.

Restart only when ingestion, uploads and processing are idle. Verify library/status, Files guidance and worker TLS readback afterward. To roll back software, retain private config and restore the compatible prior executable; do not roll back catalog or provider receipts.

Protocol versions, checksum requirements, algorithm thresholds, bounded ranges and fail-closed safeguards remain explicit constants. They are compatibility/security contracts, not customer-specific hardcoding. Search language normalization and existing media-directory conventions remain domain logic; this deployment audit is not a claim that every behavior throughout the separate VM codebase has become configurable.
