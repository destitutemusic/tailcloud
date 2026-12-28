# TailCloud v1 spec

## Problem Statement

People who use Tailscale keep files on one computer they want to reach from their other devices, and files or folders they want to hand to people outside their Tailnet — without a cloud subscription, router port-forwarding, or exposing a network share to the internet. Today that means stitching together Tailscale Serve or SMB for the Tailnet, some ad-hoc file-transfer service for outsiders, and hoping the public part is safe.

## Solution

TailCloud is a desktop app for Windows, macOS and Linux that turns any folder into a **Shared Folder** on its **Tailnet**. Every other **Device** running TailCloud discovers the **Host** automatically and browses, downloads and uploads over Tailscale Taildrive. For people outside the Tailnet, the Host Owner (or a **Client**, where the Host allows it) creates a **Share Link** — a **Download Link** or a **Drop Link** — exposed through Tailscale Funnel at `…/s/<token>`, with expiry, optional password, permanent revocation, per-link activity logs and desktop alerts. A **Recipient** needs only a browser. iOS and Android apps are Clients: they browse Hosts and request links; they do not host.

## User Stories

1. As a Host Owner, I want TailCloud to check whether Tailscale is installed and running, so that I know what to fix before anything else.
2. As a Host Owner without Tailscale, I want a link to download it and a Recheck button, so that I can install it without guessing.
3. As a Host Owner, I want to attach a folder with the native folder picker, so that it becomes a Shared Folder on my Tailnet.
4. As a Host Owner whose Tailnet lacks the Taildrive attributes or is too old, I want the exact policy snippet, a button to the admin policy page and a Recheck button, so that I can enable Taildrive without reading docs.
5. As a Host Owner, I want TailCloud to create and name the Taildrive share for me, so that I never type Tailscale commands.
6. As a Host Owner, I want the app to check readiness from the node's CapMap (`drive:share`, `drive:access`, version ≥ 1.64), so that I cannot attach a folder that silently fails.
7. As a Host Owner, I want a one-time Funnel setup step when Funnel cannot be enabled automatically, so that public links can work.
8. As a Host Owner, I want TailCloud to launch at login and stay in the tray, so that my Host stays reachable.
9. As a Host Owner, I want a warning when quitting with active links, so that I do not silently take live links offline.
10. As a Host Owner, I want a clear error when port 47800 or every Funnel port is taken, so that I know what to free instead of getting silent failure.
11. As a Host Owner, I want to see my Shared Folders on the Home screen, so that I know what is exposed.
12. As a Host Owner, I want to remove a Shared Folder, so that it stops being available to my Tailnet (and its Taildrive share is unshared).
13. As a Host Owner, I want to browse my own Shared Folders locally in the app, so that I can pick files to share.
14. As a Host Owner, I want per-folder settings for Client link requests (on/off, allowed kinds, maximum expiry, password required), so that I decide in advance what Clients may share.
15. As a Host Owner, I want Client link requests to be off for a new Shared Folder until I turn them on, so that nothing leaks unexpectedly.
16. As a Host Owner, I want to see every link under its Shared Folder with label, target, permission, expiry, status and last activity, and to copy, edit, revoke or open its log, so that I manage all links in one place.
17. As a Host Owner, I want to give a link a label, an expiry (1/7/30 days or never; default 7 days) and an optional password, so that I control how long and how tightly it is shared.
18. As a Host Owner, I want to edit a link's label, expiry or password after creating it, so that I can tighten or extend it.
19. As a Host Owner, I want to revoke a link permanently at any time, so that it stops working on the next request.
20. As a Host Owner, I want to see a per-link activity log — created, password set, expiry changed, revoked, each download and upload with size, completion and Recipient IP — so that I know what happened.
21. As a Host Owner, I want a desktop alert whenever a link is used or a link request is granted, with a setting to switch alerts off, so that I notice activity.
22. As a Host Owner, I want to clear a log or delete a link along with its log, so that old records do not linger forever.
23. As a Host Owner, I want creating a link to warn that it works only while this Host is online, so that my expectations are set.
24. As a Host Owner, I want the Funnel mount to exist only while at least one active link exists, so that nothing public stays exposed unnecessarily.
25. As a Host Owner, I want the app to pick a Funnel port (443, then 8443, then 10000 if free or already TailCloud's) and never touch Serve-private handlers or other apps' Funnel mounts, so that my existing Tailscale services keep working.
26. As a Host Owner, I want to create a Download Link for a file or a folder, so that an outsider can download it in a browser.
27. As a Host Owner, I want to create a Drop Link for a folder, so that an outsider can upload files into that folder.
28. As a Host Owner on a fresh machine, I want the same flow for any attached drive or folder, so that "attaching a drive" just means picking its folder.
29. As a Client, I want Hosts on my Tailnet to appear automatically with no addresses to type, so that discovering a Host is automatic.
30. As a Client, I want to see whether a Host is online or offline (with last seen), so that I know why I cannot connect.
31. As a Client, I want to browse a Host's Shared Folders, so that I can reach its files.
32. As a Client, I want to download or open a file, so that I can use it (opened with the OS default app).
33. As a Client, I want to upload files, including via the OS share sheet on mobile, so that I can add files to a Shared Folder.
34. As a Client, I want to create folders, rename items and delete items with a confirmation, so that I can manage files in a Shared Folder.
35. As a Client, I want clear states when Tailscale is off, the attrs are missing, Taildrive is unreachable, or no Hosts are found, so that I know what to do next.
36. As a Client, I want my Tailscale identity to be the only login, so that there are no extra accounts or passwords inside the Tailnet.
37. As a Host Owner, I want only devices owned by members of my own Tailnet to reach my Host (no shared-in guests, no tagged devices), so that outsiders cannot slip in through a device share.
38. As a Client, I want the Host's identity anchored to its Tailscale node (MagicDNS name and WireGuard; node id pinned on mobile), so that another tailnet node cannot impersonate it.
39. As a Client, I want to request a link for a file or folder where the Host allows it, so that I can share without asking the Host Owner each time.
40. As a Client, I want my request limited to the Host's pre-set permissions (kind, max expiry, password rule), so that I cannot exceed the Host's policy.
41. As a Client, I want the link straight back when my request fits, and a disabled option with a reason when it does not, so that I know where I stand.
42. As a Client, I want a "My requests" list showing status (active/expired/revoked), so that I can track the links I asked for.
43. As a Host Owner, I want Client-requested links to appear in my Links tab with the same controls as mine, so that I still manage everything.
44. As a Recipient, I want to open a Share Link in any browser with no account or Tailscale, so that receiving or sending files is easy.
45. As a Recipient, I want a password prompt first when the link has one, with wrong attempts throttled, so that guessing is impractical.
46. As a Recipient, I want the Download Link page to show the file name, size and a Download button, so that I can download it.
47. As a Recipient, I want a folder's files listed with individual downloads and a Download all `.zip`, so that I can get one or all of them.
48. As a Recipient, I want a Drop Link page that accepts several files with progress and a success message and never shows the folder's contents, so that uploading is easy and private.
49. As a Recipient, I want "This link is no longer available." for expired, revoked or unknown links alike, so that I understand without learning anything else.
50. As a Recipient, I want uploaded files to keep their names (and never overwrite an existing file — `name (1).ext` is used), so that nothing of mine is lost.
51. As a Recipient, I want links served over HTTPS with no certificate setup, so that transfers are encrypted.
52. As a user, I want the app to stay silent about my activity — no telemetry, no accounts, no servers — so that my data stays mine.
53. As a user, I want signed updates delivered automatically with a restart prompt, so that I stay current safely.
54. As a user, I want installers for Windows, macOS and Linux, an iOS App Store build, and a signed Android APK, so that installing on my platform is simple.
55. As a user, I want the app to work on a machine that already uses Tailscale Serve on port 443, so that TailCloud fits into existing setups.

## Implementation Decisions

- **Stack and shape (ADR 0001).** One Tauri 2 app (`apps/tailcloud`) for Windows, macOS, Linux, iOS and Android, with the shared React + TypeScript + Vite + Tailwind UI; a reusable Rust workspace crate `crates/tailcloud-core` holding everything substantive. pnpm workspace + Cargo workspace, one monorepo. The host service runs in-process on the desktop app's Rust side while the tray app runs; mobile builds compile the host out (Clients only). Support floor: Windows 10 1809+, macOS 13+, Ubuntu 22.04+/Fedora 38+ class, Android 10+ (API 29+), iOS 16+, Tailscale 1.64+.
- **Tailscale adapter.** Wraps the local Tailscale CLI/LocalAPI: read-only `status` (node DNSName, Tailscale IPs, CapMap incl. `drive:share`/`drive:access`, version) and `whois` on a TCP source; `drive share/unshare/list`; ServeConfig read-modify-write for Funnel mounts with ETag/If-Match; never `reset`. It is a trait, injected in tests.
- **Host file service.** HTTP on the device's Tailscale IP: port **47800** (loopback in tests). `GET /tailcloud/v1/hello` is the unauthenticated marker (app id, protocol version, role, display name, node id); every other route authenticates the TCP source with LocalAPI `whois` and allows only devices owned by members of the Host's own Tailnet (shared-in guests and tagged devices rejected). Serves browse/list, download, upload, new folder, rename, delete and Link Request operations for Shared Folders.
- **Taildrive client (ADR 0002).** Own WebDAV client over `http://100.100.100.100:8080/<login-email>/<machine>/<share>/…` (PROPFIND/GET/PUT/MKCOL/MOVE/DELETE) with the iOS ATS exception and Android cleartext opt-in. A Host browses its own Shared Folders directly from the local filesystem (a host cannot see its own machine folder through Taildrive). Unavailable states as decided: Tailscale off banner; missing attrs/old version → guided policy step; unreachable → error + Retry, no fallback transport; missing share marked unavailable; no offline cache.
- **Share registration.** Attaching a folder sanitises the Taildrive share name (lowercase a–z, `_`, spaces, `()`; anything else becomes `_`; collisions resolved), runs `tailscale drive share`, and `tailscale drive unshare` on removal. Readiness is checked from CapMap + Tailscale version before attaching.
- **Discovery and identity (ADR 0004).** Desktop Clients enumerate online peers with LocalAPI `status`, probe `<MagicDNSName>:47800/tailcloud/v1/hello` (≈800 ms timeout), refresh at start, on Tailscale peer changes and on a ≈30 s timer; memory-only list; Offline hosts stay listed with last seen; a non-TailCloud answer is ignored. Mobile Client listens on 47800 while the app is open and learns Hosts from Host-initiated announcements (device spike first; `tsnet` fallback). Mobile pins a Host's node id from the first hello and asks for confirmation if it changes.
- **Share Link model and access controls.** A Share Link has: id, 128-bit URL-safe random token, kind (Download / Drop, fixed at creation), target Shared Folder + relative path, optional label, expiry (1/7/30 days or never; default 7 days; editable), optional Argon2id password (editable), revoked flag. Revocation is immediate and permanent; the same "no longer available" page is used for unknown, expired and revoked tokens (constant-time lookup). No quotas, count limits or per-link size caps; the only ceiling is free disk (ADR 0005 floor). Per Shared Folder, the Host Owner pre-sets what Clients may request (requests off by default; allowed kinds; max expiry; password required). A Client Link Request that fits is auto-granted and appears in the Host's list; otherwise the option is disabled with a reason. Clients see only their own requests.
- **Link server routes (ADR 0003).** On the dedicated Funnel port: `/s/<token>` (Recipient page), `/s/<token>/f/<path>` (file download), `/s/<token>/zip` (streamed zip), `/s/<token>/u` (Drop upload); plain 404 elsewhere; tokens only in the path, no cookies except a 1-hour HttpOnly password session cookie scoped to `/s/<token>`; pages are minimal server-rendered HTML. Uploads: sanitised names (no separators, NUL, `.`/`..`), streamed to `.part` then atomic rename, collision becomes `name (1).ext`, at most 4 concurrent uploads per link, refused when free disk would drop below the larger of 1 GB or 5%; uploads land directly in the Drop Link's target folder. Downloads and folder zips stream on the fly. Response headers: CSP (self only), nosniff, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`, HSTS on Funnel responses. Argon2id password hashes with per-link salt; 5 wrong passwords per link+IP → 1-minute lockout doubling to 15 minutes; per-IP limit 60 requests/min (burst 30) → 429. Paths are confined to the link's target folder; symlinks pointing outside are refused; no directory listings.
- **Funnel management.** Pick the first Funnel-enabled-capable port in order 443 → 8443 → 10000 that is free or already TailCloud's; skip ports with Serve-private handlers or another app's Funnel (whole-port public); remember the choice; mount the loopback link server at `/` on it. Add the mount when the first active link exists, remove when none remain, re-assert at startup via ServeConfig read-modify-write; `--bg` persists in tailscaled. If all three ports are taken, public sharing is unavailable with an explanation. If Funnel approval is needed, guide the user through `tailscale funnel` once. TLS is entirely `tailscaled`'s Let's Encrypt certificate.
- **Logs and alerts.** Per-link log events: created, password set, expiry changed, revoked, download (file/folder, size, completed or not, Recipient IP), upload (file name, size, completed or not, Recipient IP). Kept until the link is deleted or the log cleared; revocation/expiry keeps the log. Desktop notifications on link use and on a granted Link Request, with an alert toggle.
- **Storage and settings.** Local store (SQLite) in the app data directory under the `app.tailcloud` identifier, owner-only permissions (0600): links, password hashes, logs, settings. Settings: launch at login (on by default for a Host), alerts, auto-update. No telemetry, no app-level encryption, no API keys (ADR 0005).
- **Client operations.** Browse, download/open (OS default app), upload (multi-select; mobile OS share sheet), new folder, rename, delete with confirm. No move, copy, preview, editing, background sync or offline cache.
- **Onboarding (docs/design/v1-user-flows.md §1).** Welcome → Tailscale check (link out to tailscale.com/download, Recheck) → Attach a folder (policy step / Funnel step as needed) → Home. Closing the window keeps the tray app; Quit warns when active links would stop working.
- **Release and updates (ADR 0006, ADR 0007).** Tauri signed updater manifest `latest.json` on GitHub Releases, auto-update on with restart prompt, no silent downgrade; GitHub Actions on `v*` builds/signs per platform (Windows NSIS `.exe`, macOS universal notarised `.dmg`, Linux AppImage + `.deb`, Android signed `.apk`, iOS App Store); binary `tailcloud`, identifier `app.tailcloud`; Apache-2.0 at launch, repo private until then.

## Testing Decisions

- **What a good test is here:** a test drives a real external behaviour at the highest seam and would fail if that behaviour broke for a user; it never asserts on internal modules or private functions; it runs without network or a real Tailscale, with a temp directory and an injected clock where time matters.
- **Primary seam — the core's loopback HTTP surfaces.** Integration tests start the link server and the host file service in-process on loopback with real temp folders and a fake Tailscale adapter (their JSON responses for `status`/`whois`, `drive share/unshare`, ServeConfig state). Everything behind the adapters is real: HTTP, filesystem, store, Argon2id, zip, rate limiter. Covers the hello marker, whois gate, browse/download/upload/new folder/rename/delete, Link Request grant/deny, link pages, tokens, expiry/revocation, password + cookie + lockout, uploads (collision, `.part`, disk floor, concurrency), zip, headers, rate limits, 404s.
- **Taildrive client — stub WebDAV server.** The WebDAV client is tested against a local mock WebDAV server, including the `/<login-email>/<machine>/<share>` path shape, PROPFIND parsing, error mapping and the cleartext/base-URL config.
- **Share registration — fake Tailscale adapter.** Attach/unshare tests assert the commands issued and the sanitised share names/collision resolution; the real CLI is exercised only in a manual reference-host probe.
- **Discovery — fake `status` + local hello responders.** Probing, timeout, caching, offline retention and "foreign service ignored" are tested against loopback listeners and a fake status list.
- **UI — Vitest on React components against a mocked Tauri command boundary**, plus one desktop smoke test that launches the built app and asserts the Welcome and Home screens.
- **Pure functions** get unit tests only where cheaper than the seam (share-name sanitisation, path-confinement checks, token formatting).
- **No real Tailscale, Funnel or store calls in CI.** The reference-host manual probe stays documented in `docs/research/tailscale-transport-facts.md` and ticket #8.

## Out of Scope

- Continuous Dropbox-style sync and conflict handling; file version history or recovery.
- TailCloud accounts, passwords, or per-folder permissions inside the Tailnet; shared-in guests; tagged devices; teams and organisations.
- A TailCloud-hosted relay or custom link domains; email delivery; address book; per-link quotas or download analytics beyond the per-link log; billing.
- Replacing Taildrive with a custom transport; OS-native drive mounts; in-app preview or editing; move, copy, batch operations; offline cache.
- Antivirus scanning; Android on Google Play (APK first); a public website or docs site; internationalisation.

## Further Notes

- Sources of truth: `GLOSSARY.md`; ADR 0001–0007 in `docs/adr/`; `docs/design/v1-user-flows.md`; `docs/research/tailscale-transport-facts.md`; the four `research/*` branches; the Wayfinder map (issue #1).
- Reference-host facts: Funnel on **10000** on the reference laptop (Serve owns 443/8443); Taildrive path uses the **login email** as its first segment; a host cannot see its own Taildrive machine folder; `tailscale drive share` works as the operator user with no sudo.
- Early device spikes flagged by research: mobile Taildrive cleartext (iOS ATS / Android cleartext) on device; mobile hello listener + Host-initiated announcements on iOS/Android; iOS App Review 4.2 / 4.2.3(i) risk; Tauri mobile build/store validation.
- Design prototypes still wanted (flow doc §6): Host onboarding checklist, Host Home + folder view, share and request sheets, folder link-request settings, link detail log, mobile host list/browser, Recipient pages, empty/error states.
- Execution: OpenRig rig `tailcloud-factory`, mission `tailcloud` (OPR.99.0.5); this spec maps to build slices after `01-shape-v1`.
