# FireVault Rust core

The library backend migration starts here, separately from the other computer's
VM checkout. Rust 1.100.0 matches that checkout. This crate is not yet the HTTP
server and must not replace the live Node library.

## First slice acceptance

- Read the existing version-1 editorial review store without dropping notes.
- Reject corrupt/unsupported state, unsupported decisions and stale revisions.
- Reject a save when the resolved catalog identity changed.
- Write atomically before advancing memory; preserve state on write failure.
- Match JavaScript UTF-16 note limits and safe revision ranges.
- No publication entry point: shortlist remains an editorial decision.

Run `cargo test --locked -j 1`. Dependencies are serde/serde_json for compatible
wire records, chrono for existing ISO timestamps and sha2 for metadata identity.
Keep the Cargo lockfile. No server framework is introduced before the service
boundary is implemented.

## Migration and rollout

1. Qualify this core with copied state and shared Node/Rust fixtures. Integer
   timestamp identity has a fixture; fractional file timestamps still need an
   exact JavaScript-number compatibility policy. Do not round stored timestamps.
2. Add read-only catalog, mount identity, media-range and HTTP compatibility.
3. Port durable upload sessions and verified finalize, then review mutation and
   MCP. Maintain one writer and explicit version negotiation.
4. Port import/discovery and worker orchestration, then stage the existing UI
   against Rust on a separate port and separate state copy.
5. Run real editor-to-library-to-VM-to-library acceptance against the agreed VM
   target, then qualify cutover and rollback. Preserve all receipts on rollback.

Review persistence currently requires one owning process and serialized access.
It is not a multi-process database. The caller supplies catalog-resolved identity;
passing an untrusted request identity as the authority is prohibited. HTTP must
retain host/origin authorization, bounded bodies and visible conflict responses.

No production state is modified by this crate's tests. This work does not close
VM P01–P12 or prove publishing readiness.
