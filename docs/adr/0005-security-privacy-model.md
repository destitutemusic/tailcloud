# Security, privacy and threat model for v1

The only internet-facing surface is the Funnel port running the link server. Tailnet file access rides Tailscale's WireGuard through Taildrive and is governed by Tailscale policy grants. The 47800 app service's Link Request routes authenticate tailnet callers with LocalAPI `whois`, while its `/tailcloud/v1/hello` marker and mobile announcements are unauthenticated presence only; public Share Links authenticate with unguessable link tokens and per-link password sessions. V1 defends against internet attackers who hold or guess a Share Link and against hostile Recipient uploads, treats tailnet members as trusted users while verifying them anyway, and trusts the Host OS and Tailscale itself. Out of scope: a compromised Host OS or malicious Tailscale/tailscaled, physical device access, a hostile tailnet admin, denial of service through Tailscale's relay or bandwidth limits, and malware scanning.

## Consequences

**Public link hardening**

- Tokens are 128-bit CSPRNG values in the path only; unknown, expired and revoked tokens all show the same "This link is no longer available." page (no oracle), compared in constant time.
- Rate limits: public link routes capped per IP (60 requests/min, burst 30) → 429; 5 wrong passwords per link+IP → 1-minute lockout doubling to 15 minutes. The per-IP key is the trusted `X-Forwarded-For` value written by the local `tailscaled` Serve/Funnel proxy (client-supplied headers ignored; fallback `127.0.0.1` when XFF is absent in loopback tests), because the link server binds only `127.0.0.1`. After a correct password a short-lived HttpOnly cookie scoped to `/s/<token>` (1 hour) carries the session.
- Passwords stored as Argon2id hashes with a per-link salt; never plaintext, never logged; no hints.
- Uploads: file names sanitised (no path separators, NUL, `.` or `..`); streamed to a `.part` file and atomically renamed, with `.part` files removed on abort and at startup; at most 4 concurrent uploads per link; an upload is refused if it would leave less than 1 GB or 5% of the disk free (whichever is larger); **no AV scanning in v1** — Drop uploads are labelled untrusted on the Recipient upload page and the Host surface.
- Filesystem confinement: every resolved path must stay inside the link's target folder; symlinks pointing outside are refused; no directory listings.
- Response headers on link pages: CSP (self only), `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`, HSTS set by the link server and verified at the loopback seam and on the reference host.

**Tailnet and local boundaries**

- The 47800 app service binds only the Tailscale IP on port 47800; link server binds only `127.0.0.1`; nothing on the LAN; TLS for public traffic is Tailscale's, never plaintext to the internet.
- Every 47800 route except the unauthenticated `/tailcloud/v1/hello` marker is authorised by `whois` on the TCP source (member devices only; shared-in guests and tagged devices rejected); client-supplied headers are never trusted as identity. Taildrive file access follows Tailscale policy grants (`autogroup:member` -> `autogroup:self` in the guided snippet). The public link server authenticates with link tokens/password sessions; it uses only the trusted `X-Forwarded-For` written by the local `tailscaled` proxy, for rate limiting and logs, never as identity.

**Privacy**

- No telemetry, no analytics, no crash reporting, no phone-home in v1; TailCloud has no servers of its own.
- Tokens, password hashes, activity logs (which include trusted `X-Forwarded-For` Recipient IPs for public links, `LoginName` for tailnet Link Requests, and file names) and settings stay in the app's local data directory with owner-only permissions (0600); never uploaded; logs are cleared by the Host Owner. No user-agent or cookie tracking is stored.
- TailCloud adds no encryption to user files or its own store beyond the OS; docs advise full-disk encryption.
- No API keys or service credentials exist in v1; Tailscale sign-in stays with Tailscale.

**Updates**

- The Tauri updater verifies a signed update manifest (key embedded in the app) over HTTPS before installing; no silent downgrade; auto-update on by default with a restart prompt, toggleable in Settings.
