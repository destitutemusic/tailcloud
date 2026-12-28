# Taildrive is the tailnet file-access layer, spoken to by the app's own WebDAV client

TailCloud's tailnet file access is built on Tailscale Taildrive: the app uses its own WebDAV client from the Rust core on all five platforms (against `http://100.100.100.100:8080/<tailnet>/<machine>/<share>/…`), and on a desktop Host attaching a folder creates the Taildrive share (`tailscale drive share`) with a sanitised name, removing it unshares it. `<tailnet>` is `CurrentTailnet.Name` from LocalAPI `status` (equivalent to `NetMap.Domain`), not `LoginName` or the MagicDNS suffix; the Client can also discover the segments from a WebDAV root `/` PROPFIND and percent-encodes each segment. Taildrive is the only tailnet file layer; the 47800 app service carries hello, `whois` and Link Request routes only. Tailscale's policy file still gates Taildrive (`drive:share`, `drive:access`, the `tailscale.com/cap/drive` `rw` grant), so the app checks the node's CapMap and walks the Host Owner through a one-time policy step showing the exact snippet in `docs/design/v1-user-flows.md` §1 instead of failing silently; Share Links (Funnel) stay independent of Taildrive.

## Considered Options

- **OS-native mounts only** (Explorer, Finder, Files, Android WebDAV app, davfs2) — uneven UX, the app could not rely on it; kept as a possible later "mount it as a drive" extra.
- **A custom app-to-app transport** (or Serve/WebDAV served by TailCloud) — research said it is the safer base for a zero-config five-platform product, but the owner chose Taildrive for v1; a TailCloud-owned service remains the fallback if Taildrive's limits prove unacceptable.
- **Tailscale's own file-sharing surfaces** — no app-level UI or link/access-control model.

## Consequences

- Host (sharing) is desktop-only: Windows, macOS and Linux; iOS and Android are clients only. Shared-in devices from another tailnet cannot access Taildrive. The guided policy snippet grants only `autogroup:member` -> `autogroup:self`; an admin who explicitly grants tagged devices is outside TailCloud's enforcement.
- Plain HTTP inside the WireGuard tunnel; the app needs the iOS ATS exception and Android cleartext opt-in for `100.100.100.100`. iOS returns HTTP 403 to plain HTTP clients unless the exception is set.
- Share names are lowercased with anything outside the Taildrive alphabet (a–z, 0–9, `_`, spaces, `()`) replaced by `_`; collisions are resolved by the app with `(1)`, `(2)`, … suffixes.
- A Host cannot see its own machine folder in its own Taildrive view; discovery of hosts and machines is the separate discovery design.
- Taildrive is alpha; no published performance numbers. Policy edits need a tailnet Owner/Admin (admin console); the app never edits policy.
- Unavailable states: Tailscale off → banner; attrs missing or Tailscale < 1.64 → guided policy step with Recheck; Taildrive unreachable → error with Retry and no fallback transport; a missing share → marked unavailable, never auto-deleted. Because the Host cannot read tailnet grants from its own CapMap, a missing `tailscale.com/cap/drive` grant surfaces on the Client as an explicit Taildrive access/denied error with a policy hint, never a silent empty folder list. No offline cache in v1.
