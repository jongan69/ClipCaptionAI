# Security boundaries and reporting

FireVault currently supports a trusted LAN deployment. Its web library is not a tenant-isolated internet service: LAN users can browse and perform supported mutations. Host/origin checks and anti-CSRF tokens do not authenticate individual users. Do not expose its web port through public forwarding or a tunnel as a commercial service.

The processing endpoint is separate: pinned TLS, scoped bearer credentials, address restrictions, expiring leases, source hashes and bounded media ranges are mandatory. Worker authorization never grants publication approval. Keep credentials, CA private keys, runtime databases, model weights, footage and provider receipts outside Git.

For a vulnerability, use GitHub's private vulnerability reporting if enabled on this repository. Otherwise contact the maintainer through a private channel already established with you. Do not publish exploit details, credentials, private media or logs in an issue. A public issue may request a private contact without including sensitive details. There is no guaranteed response SLA for this development version.

Before customer distribution, close the security gates in [release readiness](docs/FIREVAULT-RELEASE-READINESS.md), including clean-install secret provisioning, account authorization where applicable, dependency review, restore qualification and update/rollback testing. Never weaken validation or replay protections to unblock deployment.
