# Contributing

Read AGENTS.md before editing. Use Bun and the existing lockfile. `dev` is active development; `main` is production. Preserve local changes and do not force-push. Scope work to an issue and submit reviewed dev changes through a pull request to main. Do not merge an unqualified release merely because the branch is synchronized.

Use the narrowest relevant test first. `bun run firevault:check` runs serialized Rust, Node, Bun worker and Python qualification checks. It requires the documented local toolchains and FFmpeg; it must not send provider requests or mutate production state. Run checks on synthetic fixtures, not customer footage. GitHub Actions failures are not a blocker under the owner's policy; attach local evidence and state missing checks explicitly.

Never commit secrets, source footage, runtime databases, private receipts, model downloads or machine-specific worker credentials. Describe API and persisted-state compatibility, tests, known limitations and rollback in each PR. Human review and provider publication receipts are separate from processing success.
