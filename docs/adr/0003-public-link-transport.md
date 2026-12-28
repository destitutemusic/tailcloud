# Public link transport: Tailscale Funnel on one auto-picked port, `/s/<token>` URLs

A Host serves its public Share Links with its own loopback link server, exposed to the internet by Tailscale Funnel on one port per Host; `tailscaled` terminates TLS with its auto-renewed Let's Encrypt certificate for the node's `*.ts.net` name. The app auto-picks the first free (or already-TailCloud-owned) Funnel port in the order 443 → 8443 → 10000, skips ports owned by Serve-private handlers or another app's Funnel, and reconciles the Funnel mount itself — added with the first active link (not revoked and not expired), removed with the last, re-asserted at startup. Recipient URLs are `https://<machine>.<tailnet>.ts.net[:port]/s/<token>` with 128-bit URL-safe random tokens; `/` and every unknown path return a plain 404.

## Considered Options

- **A TailCloud-hosted relay** — out of scope for v1 (server, cost, custom domains); the transport sits behind the link server, so a relay can replace Funnel later.
- **Custom domains** — not possible with Funnel (`*.ts.net` only).
- **Mounting one path per link via `--set-path`** — rejected: the app owns the whole dedicated port and handles routing itself.

## Consequences

- Port rules: never run any reset command for serve or funnel (they wipe the whole ServeConfig); never enable Funnel on a Serve-private port (a Funnel port is public in full); if 443, 8443 and 10000 are all taken by other services, public sharing is unavailable and the app says why.
- Routes on the dedicated port: `/s/<token>` (Recipient page), `/s/<token>/f/<path>` (file download), `/s/<token>/zip` (Download all), `/s/<token>/u` (upload endpoint); plain 404 elsewhere. Tokens only in the path, no tracking cookies (the 1-hour HttpOnly password-session cookie scoped to `/s/<token>` is intended), `Cache-Control: no-store`, `Referrer-Policy: no-referrer`; a token is immutable — revoking kills it for good.
- Transfer flow: Drop Link uploads land directly in the folder the link targets, never overwrite (`name (1).ext`), stream to a `.part` file renamed on completion; downloads and folder zips stream on the fly; multiple files per upload; the only ceiling is free disk space.
- Enforcement: every request checks the link's live state; revoked or expired renders "This link is no longer available." on the next request.
- Host offline (asleep, logged out, Tailscale down, app quit): the Recipient sees a browser/Tailscale error or 502; links stay listed and resume when the Host and app return — no queueing, retry or relay fallback. Link creation warns that the link only works while the Host is online.
- Funnel is beta with non-configurable bandwidth limits, publishes the machine and tailnet names in Certificate Transparency, and breaks the URL if the machine or tailnet is renamed; first-run Funnel approval is interactive if the tailnet lacks the `funnel` attribute (the app guides the user with `tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port>` instead of assuming it, always naming the chosen port and loopback target, never omitting `--https` and never running a reset command, and verifies 443/8443 Serve-private handlers stay private).
