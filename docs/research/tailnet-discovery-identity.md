# Tailnet host discovery and identity verification for TailCloud v1

**Date:** 2026-12-28
**Ticket:** GitHub issue #7 — "Research tailnet host discovery and identity verification"
**Status:** Research notes and a v1 recommendation. No stack or architecture is selected here.

## Scope and method

- **Question:** how can a consumer app on Windows, macOS, Linux, Android and iOS (a) discover which tailnet peers run TailCloud with zero manual configuration, and (b) verify the identity of connecting devices and users?
- **Primary sources:** official Tailscale documentation under `https://tailscale.com/docs/...`; Tailscale source at commit `b3c6c81757947c70eb17104a2c5403dfbf3580a5` (the same pin used by `docs/research/tailscale-transport-facts.md`); `tailscale/libtailscale` and `tailscale/tailscale-android` documentation/source for embedded/mobile options; and read-only checks on the reference Linux host (`tailscale` 1.104.7).
- **Related prior research:** `docs/research/tailscale-transport-facts.md` sections 4 and 5 cover Serve identity headers, `whois`, MagicDNS, `status --json`, Taildrive, Services and the reference host's occupied Serve ports. This note focuses on the cross-platform LocalAPI/CLI picture (especially Windows and macOS variants, and the mobile gap), the probing convention, and a concrete v1 recommendation.
- **Labels:** **FACT** = verified from a cited primary source; **UNCERTAIN** = sources conflict, only indirectly implied, or a platform behavior was not tested; **COULD NOT VERIFY** = not found in the primary sources checked. Absence of documentation is not proof of absence.
- **Live host note:** local checks were read-only. This host has `OperatorUser=user`, so the live CLI/LocalAPI tests below show read access and do not demonstrate a denial of writes.

---

## 1. Cross-platform LocalAPI and CLI access

### Summary table

| Platform | Normal client transport | Unprivileged app access | Notes |
|---|---|---|---|
| Linux | Unix socket `/var/run/tailscale/tailscaled.sock` (or `/run/tailscale/tailscaled.sock`) | Connect + read allowed; write requires root, daemon's non-root UID, operator, or local admin | Socket is mode `0666` because peer credentials are used. ([`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L53-L93); [`unixsocket.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/unixsocket.go#L45-L91); [`ipnauth.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnauth/ipnauth.go#L158-L208)) |
| Windows | Named pipe `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled` | Pipe DACL grants read/write to `BUILTIN\Users` and `SYSTEM`; LocalAPI returns read+write for callers allowed to connect | Only administrators may create pipes under the protected prefix; active-session user check is "last user wins". ([`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L24-L58); [`pipe_windows.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/pipe_windows.go#L105-L165); [`server.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L336-L355)) |
| macOS (open-source/standalone CLI) | Unix socket `/var/run/tailscaled.socket` | Same peer-credential model as Linux | CLI integration installs `/usr/local/bin/tailscale` on the Standalone variant. ([`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L53-L93); [CLI docs](https://tailscale.com/docs/reference/tailscale-cli)) |
| macOS (GUI: App Store / macsys standalone) | Localhost TCP on an ephemeral port plus a proof token; not the plain Unix socket | App Store: per-user proof file found with `lsof`; macsys: `/Library/Tailscale/ipnport` + read-write token (root/admin) and world-readable read-only token | Admin/root gets read-write; other users get read-only. Sandboxed third-party access is not documented as a public API. ([`safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L94-L121); [`safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L303-L356); [tailscaled docs](https://tailscale.com/docs/reference/tailscaled)) |
| Android | No Tailscale CLI; Play Store app runs as an Android VPN service | No app-visible LocalAPI found; apps can use ordinary sockets over the Tailscale VPN | CLI docs state there is no CLI support for Android/iOS. `paths.go` Android socket is for a userspace `tailscaled` under Termux, not the normal app. ([CLI docs](https://tailscale.com/docs/reference/tailscale-cli); [`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L69-L76); [Android install](https://tailscale.com/docs/install/android)) |
| iOS | No Tailscale CLI; client is an iOS Network Extension | No third-party LocalAPI path found; apps can use ordinary sockets over the Tailscale VPN | Same CLI gap; no iOS-specific shared socket/pipe is documented. ([CLI docs](https://tailscale.com/docs/reference/tailscale-cli); [iOS install](https://tailscale.com/docs/install/ios)) |

### Linux

- **FACT:** `DefaultTailscaledSocket` returns `/var/run/tailscale/tailscaled.sock` on Linux when `/var/run` exists, otherwise `tailscaled.sock`. ([`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L53-L93))
- **FACT:** Unix-socket permissions are `0666` when the platform uses peer credentials, and `0600` otherwise; Linux uses peer credentials. ([`unixsocket.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/unixsocket.go#L83-L91); [`safesocket.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket.go#L176-L193))
- **FACT:** LocalAPI gives Unix-socket callers `read=true`, and `write=true` only for root, the same non-root UID as the daemon, the configured operator, or a local admin. On Linux only root is a local admin; on macOS the `admin` group is. ([`server.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L336-L355); [`ipnauth.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnauth/ipnauth.go#L158-L225); [operator docs](https://tailscale.com/docs/reference/tailscale-cli))
- **FACT:** `tailscale set --operator=<unix-user>` lets a non-root user manage port Serve/Funnel targets, but serving files/directories/Unix sockets still requires root. ([prior research §6](tailscale-transport-facts.md#6-host-service-on-linux); [Serve docs](https://tailscale.com/docs/features/tailscale-serve#limitations))

### Windows

- **FACT:** The default Windows socket is the named pipe `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled`. The protected prefix is the trust anchor: only administrators may create pipes under it. ([`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L24-L58))
- **FACT:** `tailscaled` listens with a DACL that "provides read/write access to all users and the local system": `D:P(A;;GWGR;;;BU)(A;;GWGR;;;SY)`. Clients connect requesting generic read/write with identification-level impersonation. ([`pipe_windows.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/pipe_windows.go#L23-L29); [`pipe_windows.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/pipe_windows.go#L105-L121))
- **FACT:** On Windows, `actor.Permissions` returns `(true, true)` for callers allowed to connect. Whether a user may connect is decided by `checkConnIdentityLocked`; if another local user is active, the request is rejected (`CheckIPNConnectionAllowed`, "Tailscale already in use"). The source calls this a "last-user-wins" model and says the permission model is being changed (`tailscale/corp#18342`). ([`server.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L249-L287); [`server.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L336-L355); [`local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/local.go#L5172-L5210))
- **FACT:** If the default pipe does not exist, the client may try `\\.\pipe\tailscale-<SID>` for a per-user `tailscaled --windows-mode=dev`, and verifies that the pipe is owned by and accessible only to the current user. ([`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L37-L51); [`client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L105-L155); [`pipe_windows.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/pipe_windows.go#L31-L103))
- **Consequence for TailCloud:** an unprivileged Windows app running as the same active user can use `status`, `whois` and Services over the pipe, but it is not confined to read-only LocalAPI; it could also attempt writes. TailCloud should still call only read endpoints and should expect a possible "in use by another user" error under fast user switching. **UNCERTAIN:** whether all Windows deployments use the same active-user check after `tailscale/corp#18342` lands; source at the pinned commit is explicit about the current model.

### macOS variants

- **FACT:** There are three ways to run Tailscale on macOS: App Store GUI, standalone/notarized (macsys) GUI, and the open-source CLI/daemon split. The GUI variants bundle the daemon (`IPNExtension` or `io.tailscale.ipn.macsys.network-extension`) and CLI into one app binary; only the open-source variant has the typical `tailscale`/`tailscaled` split. ([tailscaled docs](https://tailscale.com/docs/reference/tailscaled))
- **FACT:** The CLI is available on macOS; for the App Store variant it is bundled at `/Applications/Tailscale.app/Contents/MacOS/Tailscale`. When scripting, set `TAILSCALE_BE_CLI=1` so invoking the binary does not open the GUI. On the Standalone variant, CLI integration installs `/usr/local/bin/tailscale`. ([CLI docs](https://tailscale.com/docs/reference/tailscale-cli))
- **FACT:** The open-source/CLI default socket on macOS is `/var/run/tailscaled.socket`. ([`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L59-L61))
- **FACT:** GUI variants do not use that Unix socket directly. The App Store client publishes a per-user `sameuserproof-<port>-<token>` proof file in its container and keeps it open so that a CLI running as the same user can find it with `lsof` (matching process `IPNExtension`). ([`safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L303-L312); [`safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L448-L484))
- **FACT:** The macsys standalone client runs its extension as root and serves every local user. It publishes:
  - `/Library/Tailscale/ipnport` → symlink containing the localhost port;
  - `/Library/Tailscale/sameuserproof-<port>` → read-write token, mode `0640`, readable by root and the `admin` group;
  - `/Library/Tailscale/sameuserproof-ro-<port>` → read-only token, mode `0644`, readable by any local user, granting only handlers that do not change node state.
  ([`safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L314-L356); [`safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L418-L446))
- **FACT:** Token selection order for a CLI is: App Store proof via `lsof`, then macsys read-write proof, then macsys read-only proof. A non-admin user falls back to the read-only token and is marked `IsReadOnly`. ([`safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L486-L507); [`safesocket.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket.go#L148-L163))
- **UNCERTAIN / not documented as a third-party API:** the `sameuserproof`/`ipnport` files are Tailscale's internal CLI-to-GUI authentication mechanism; no Tailscale doc promises them as an integration API for arbitrary consumer apps. A sandboxed App Store third-party app may not be able to read the App Store client's container proof or `lsof` another process. **Best-supported reading:** on macOS, either invoke the bundled/official `tailscale` CLI (setting `TAILSCALE_BE_CLI=1` in scripts) or use the open-source standalone daemon/socket; do not assume a sandboxed app can read the GUI proof files. This needs testing on each macOS distribution variant.

### Android and iOS

- **FACT:** The official CLI docs say: "There is no CLI support for iOS and Android." ([Tailscale CLI docs](https://tailscale.com/docs/reference/tailscale-cli))
- **FACT:** The Android and iOS installation flows configure the Tailscale client as a VPN (Android VpnService / iOS VPN configuration). ([Install Android](https://tailscale.com/docs/install/android); [Install iOS](https://tailscale.com/docs/install/ios))
- **FACT (source):** `paths.go` has no iOS-specific LocalAPI socket branch. The Android branch returns `filepath.Join(os.TempDir(), "tailscaled.sock")` with the comment that Android has no `/var` and this is for "a userspace tailscaled under Termux"; it is not a shared socket exposed by the normal Play Store app. ([`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L69-L76))
- **FACT (source):** `tailscale-android`'s `libtailscale` bridge has an in-process `App.CallLocalAPI` method callable from the Tailscale Android app's Kotlin/Go boundary; it is not an exported third-party Android API. No public third-party LocalAPI/IPC endpoint for the normal Tailscale mobile apps was found in the source checked. ([`tailscale-android/libtailscale/localapi.go`](https://github.com/tailscale/tailscale-android/blob/main/libtailscale/localapi.go#L26-L45))
- **COULD NOT VERIFY:** an official statement that third-party apps are prohibited from using the mobile Tailscale clients' LocalAPI. **Best-supported reading:** the normal Tailscale Android/iOS clients provide *ordinary network connectivity* to the tailnet (so a TailCloud app can open/listen on TCP sockets over the Tailscale VPN), but do not expose `tailscale status --json` or `whois` LocalAPI to another app. App sandboxing and the absence of a documented public API support treating mobile LocalAPI as unavailable.
- **Consequence:** a mobile TailCloud app cannot call `status` to enumerate peers or `whois` to map a source IP to a user/device via the system Tailscale client. Any design that depends on peer enumeration or host-side `whois` must either (a) obtain the peer list some other way, or (b) embed its own Tailscale node (see §6).

---

## 2. What an unprivileged app may call

- **FACT:** LocalAPI routes live under `/localapi/v0/`; source notes they are "not necessarily stable APIs ... an internal implementation detail." The Go `local.Client` documentation pins some methods as stable and says methods without an explicit maturity note are unstable. ([`localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L311-L339); [`client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L5-L11))
- **FACT — stable Go client APIs relevant here:** `Client.Status` / `StatusWithoutPeers` and `Client.WhoIs` (plus `WhoIsForService`, `WhoIsForIP`, `WhoIsNodeKey`, `WhoIsProto`) are marked "considered a stable API." `GetServices` has no stability note. `DoLocalRequest` is explicitly unstable. ([`client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L352-L361); [`client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L781-L801); [`client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L1748-L1754))
- **FACT — read-only handlers needed by TailCloud:** `GET /localapi/v0/status` requires `PermitRead`; `GET /localapi/v0/whois` requires `PermitRead`; `GET /localapi/v0/services` requires GET and is available to read callers (it has no separate `PermitRead` check in the handler). Source also logs all non-GET/HEAD/OPTIONS requests. ([`localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L559-L563); [`localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L847-L862); [`localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L1941-L1953))
- **FACT — writes and sensitive endpoints:** mutating handlers check `PermitWrite` (e.g. id-token, set-device-attrs, Serve config, logout, start/stop, set-expiry-sooner, debug/logtap). `GET /localapi/v0/dns-query` also requires `PermitWrite` "for privacy reasons"; `bugreport` requires `PermitRead`. ([`localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L354-L359); [`localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L1758-L1771); [LocalAPI Serve auth](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/serve.go#L26-L135))
- **FACT:** The CLI JSON format for `tailscale status --json` is explicitly subject to change (the local help prints a warning), while the Go `Client.Status` method is marked stable. The CLI `whois --json` is the same LocalAPI lookup. ([`tailscale status --help` local output]; [CLI docs](https://tailscale.com/docs/reference/tailscale-cli#status); [CLI docs](https://tailscale.com/docs/reference/tailscale-cli#whois))
- **Practical v1 reading:** use `status` and `whois` only on desktop OSes; treat the raw JSON shape as a versioned integration boundary (tolerate missing/new fields, pin a minimum Tailscale version, fall back to `tailscale status --json`/`whois` CLI). Do not depend on write endpoints, `dns-query`, or debug endpoints.

---

## 3. Identity verification on the host

### Serve identity headers

- **FACT:** Serve's HTTP reverse proxy adds `Tailscale-User-Login` (login name), `Tailscale-User-Name` (display name), and `Tailscale-User-Profile-Pic` for tailnet traffic from **user-owned** source devices. It strips incoming copies of those headers (plus underscore variants, `Tailscale-Funnel-Request`, `Tailscale-Headers-Info`) before adding authoritative values, preventing spoofing. Source also sets `Tailscale-Headers-Info: https://tailscale.com/s/serve-headers`. ([Serve docs, identity headers](https://tailscale.com/docs/features/tailscale-serve#identity-headers); [`serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L1229-L1287))
- **FACT:** Identity headers are **not** populated for traffic from **tagged** devices; they are populated for external users who accepted a device share. They are **not** populated for **Funnel** traffic. ([Serve docs, identity headers](https://tailscale.com/docs/features/tailscale-serve#identity-headers); [Tailscale identity](https://tailscale.com/docs/concepts/tailscale-identity))
- **FACT:** Serve can optionally forward selected app capabilities in `Tailscale-App-Capabilities` with `--accept-app-caps` (Tailscale v1.92+), for both user and tagged sources; it is stripped from incoming requests and is not available for Funnel. This is the documented route for per-feature permissions or tagged-device authorization. ([Serve docs, app capabilities header](https://tailscale.com/docs/features/tailscale-serve#app-capabilities-header); [`serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L1297-L1335))
- **FACT:** Tailscale recommends binding the backend to localhost when relying on identity headers; otherwise a caller that can reach the service directly can supply arbitrary header values. ([Serve docs, identity headers tip](https://tailscale.com/docs/features/tailscale-serve#identity-headers))
- **FACT:** If Serve is used only as a TCP/TLS-terminated-TCP forwarder, no HTTP identity headers are injected; use PROXY protocol v2 plus `whois` if the original source IP is needed. ([prior research §4](tailscale-transport-facts.md#4-tailnet-identity-at-the-local-app); [Serve CLI docs](https://tailscale.com/docs/reference/tailscale-cli/serve))

### LocalAPI `whois` / CLI `whois`

- **FACT:** `tailscale whois <tailscale-ip>[:port]` looks up the machine and user associated with a Tailscale IP; `--json` returns JSON. `tailscale whoami` is the local node equivalent. ([CLI docs](https://tailscale.com/docs/reference/tailscale-cli); local `tailscale whois --help` / `whoami --help`)
- **FACT:** LocalAPI exposes `GET /localapi/v0/whois?addr=<tailscale-ip[:port]>` (also `proto`, `svc_name`, `dst_ip`, and node-key lookup in source). The Go client's `WhoIs` is marked a stable API. ([`localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L559-L598); [`client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L352-L361))
- **FACT:** The response carries `Node` (including `StableID`, `Name`, `User`, `Addresses`, and `Tags` for tagged devices), `UserProfile` (`ID`, `LoginName`, `DisplayName`, optional `ProfilePicURL`, `Groups`), and `CapMap` (grants/capabilities). On the reference host, `tailscale whois --json 100.111.215.101` returned the Windows peer's `Node` and `UserProfile.LoginName`; `tailscale whoami --json` returned the local node. ([prior research §4](tailscale-transport-facts.md#4-tailnet-identity-at-the-local-app); [`tailcfg/tailcfg.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/tailcfg.go#L325-L337); live output below)
- **FACT:** `whois` only resolves tailnet source IPs from the netmap. Serve's header helper returns no identity headers when `WhoIs` fails, explicitly for "traffic from outside of Tailnet (funneled or local machine)." ([`serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L1247-L1250))
- **FACT:** When an app listens directly on its Tailscale IP (not behind Serve), it sees the peer's Tailscale source address and can authorize by calling `whois`/LocalAPI; Tailscale's identity docs describe this as the identity integration path. Behind Serve on localhost, the immediate peer is localhost, so the app needs Serve headers or an original-source forwarding mechanism (PROXY protocol v2). ([Tailscale identity](https://tailscale.com/docs/concepts/tailscale-identity#identitys-role-in-secure-connections); [prior research §4](tailscale-transport-facts.md#4-tailnet-identity-at-the-local-app))

### Consequences for verifying "devices and users"

- **FACT:** Serve identity headers identify a **user** (login/display name), not a specific device; tagged devices have no user headers. `whois` returns both node identity (`StableID`, `Name`, `Tags`, addresses) and user identity (`LoginName`, `DisplayName`, `Groups`) plus capabilities. ([Serve docs](https://tailscale.com/docs/features/tailscale-serve#identity-headers); [Tailscale identity](https://tailscale.com/docs/concepts/tailscale-identity); [`tailcfg.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/tailcfg.go#L325-L337))
- **FACT:** Public Funnel visitors have no Tailscale identity and no `Tailscale-User-*` headers; any public link/upload surface needs its own unguessable-token authorization layer. Tailscale identity is tailnet-only. ([Serve docs](https://tailscale.com/docs/features/tailscale-serve#identity-headers); [Tailscale identity](https://tailscale.com/docs/concepts/tailscale-identity))
- **FACT:** Serve access is subject to tailnet ACLs; `autogroup` selectors and grants can scope which users/devices reach the host or a Service. ([Serve docs](https://tailscale.com/docs/features/tailscale-serve#get-started-with-serve); [policy syntax](https://tailscale.com/docs/reference/syntax/policy-file#autogroups))
- **Implication:** for TailCloud's requirement to verify **both** connecting users and devices, host-side `whois` is the stronger primitive; Serve headers are a convenience for user login but are insufficient for device identity and absent for tagged/Funnel sources. For a user-owned app like TailCloud, `UserProfile.LoginName` plus `Node.StableID`/`Node.Name` gives both user and device; `Node.Tags` identifies tagged devices.

---

## 4. Discovery: what Tailscale provides and what it does not

### Existing surfaces

- **FACT:** MagicDNS registers `<machine-name>.<tailnet-dns-name>` (for example `monitoring.yak-bebop.ts.net`) for each device and adds search domains so short names work. Shared-in devices require the full domain name and Tailscale v1.4+. Changing a machine name changes its DNS name. ([MagicDNS docs](https://tailscale.com/docs/features/magicdns))
- **FACT:** `tailscale status --json` returns machine-readable status including `Peer` entries with `DNSName` (trailing dot), `TailscaleIPs`, `OS`, `Online`, `Tags`, `UserID`, `PeerAPIURL`, `CapMap`, etc.; local JSON also includes top-level `MagicDNSSuffix` and `Self`. The CLI warns the JSON format is subject to change; the Go `Client.Status` API is marked stable. ([`ipnstate.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnstate/ipnstate.go#L33-L92); [`client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L781-L801); local output)
- **FACT:** Tailscale has no documented MagicDNS SRV/DNS-SD service advertisement and no generic "which peers run app X" registry. MagicDNS is hostname registration; control-provided extra DNS records only support A/AAAA in source; the SRV resolver found earlier is in the exit-node DNS path. Taildrive peer discovery is Taildrive-specific only. ([prior research §5](tailscale-transport-facts.md#5-discovery-how-devices-find-hostsservices-without-manual-ips-or-ports); [MagicDNS docs](https://tailscale.com/docs/features/magicdns))
- **FACT:** Thus a TailCloud client that can read LocalAPI can enumerate **all** tailnet peers and their MagicDNS names, but Tailscale does not tell it which peers run TailCloud or on what port. That requires an app convention (probing a known port/path or a service directory).

### Proposed probing convention (design proposal, not a Tailscale fact)

**Fixed convention:** use one fixed, unprivileged TCP port — for discussion, `47800/TCP` — and a versioned HTTP path:

```
GET http://<magicdns-name>:47800/tailcloud/v1/hello
```

Return a small JSON document, e.g.:

```json
{
  "service": "tailcloud",
  "protocol": 1,
  "role": "host",
  "host_id": "nXXXXXXXXXXXXCNTRL",
  "node_name": "host.tailnet.ts.net.",
  "version": "0.1.0"
}
```

- **Host binding:** bind only to the node's Tailscale address(es) (obtained from LocalAPI `Self.TailscaleIPs`), not `0.0.0.0`, so the service is not exposed on LAN/Wi-Fi. Verify the address is in `100.64.0.0/10` or `fd7a:115c:a1e0::/48`; reject other source/destination addresses. If binding all interfaces for simplicity, reject non-tailnet source addresses and enforce `whois` on every request.
- **Transport:** plain HTTP is encrypted on the wire by Tailscale's WireGuard transport; Tailscale's own Taildrive uses HTTP over the tailnet for this reason. TLS via Serve/`tsnet.ListenTLS` is optional and adds certificate/Serve-config complexity. If using Serve, mount a path such as `--set-path=/tailcloud` on an existing HTTPS port or use a dedicated port; Serve gives identity headers, but the host still needs `whois` for device identity and tagged devices. ([Taildrive docs](https://tailscale.com/docs/features/taildrive#how-it-works); [Serve docs](https://tailscale.com/docs/features/tailscale-serve))
- **Health/hello semantics:** the hello endpoint must be unauthenticated only to allow discovery; it must not reveal file names, directory listings, or other private data. It returns product marker, protocol version, host/node identity and maybe capabilities. All real API endpoints require a valid tailnet source and `whois` authorization.
- **Desktop discovery algorithm (LocalAPI available):**
  1. Read `GET /localapi/v0/status?peers=true` (or `tailscale status --json` as fallback).
  2. Iterate `Peer` values; keep `Online == true`; skip `Self`; consider both `DNSName` (trim the trailing dot) and `TailscaleIPs` as candidates.
  3. Concurrently probe `http://<DNSName>:47800/tailcloud/v1/hello` with a short timeout (e.g. 500 ms–1 s) and bounded concurrency (e.g. 8–16). A host that answers with the expected `service: "tailcloud"` marker is a TailCloud host.
  4. Cache results with a TTL (e.g. 30–60 s) or refresh on `watch-ipn-bus` changes; never hard-code IPs because MagicDNS names can change in the admin console and addresses change if a node is recreated.
  5. Optionally probe on the tailnet's own DNS name obtained from `MagicDNSSuffix`/`DNSName`; use FQDN for shared-in devices.
- **Why this is the right kind of convention:** it requires no manual address entry, no admin-console edits, no ACL edits if the tailnet allows the port, and no Tailscale Services. It works with the reference host even though Serve already owns 443/8443; the fixed port avoids touching existing Serve/Funnel config. Its costs are that every TailCloud host must listen on a fixed port and clients must probe peers (a port-scan-like pattern), and ACLs/firewalls may block the port.
- **ACL/firewall caveat:** Tailscale tailnet policy controls which ports/devices can reach the host; a restrictive policy (e.g. one that only allows ports 22/443) will block `47800`. Windows/macOS host firewalls may also prompt or block inbound on a custom port. A fallback to Serve HTTPS port 443/path is useful where policy only permits 443, at the cost of Serve configuration and identity-header trust notes.

### The mobile discovery gap

- **FACT:** On Android/iOS the normal Tailscale client does not expose the LocalAPI or CLI to a third-party app (§1). Therefore a TailCloud mobile app cannot enumerate `status` peers or call `whois` through the system client, even though it can open ordinary TCP connections to tailnet hosts through the system VPN.
- **Options considered:**
  1. **Host-initiated announcement + mobile listener (recommended for client-only mobile in v1).** Any TailCloud desktop **host** already has LocalAPI `status` and probes online peers to discover other hosts; it can probe the same fixed port on every online peer. A mobile TailCloud app listens on the same fixed port while running; when a desktop host probes it, the host's `hello` request can include its host identity/role, and the mobile app records that host. This gives the mobile app a zero-config host list without embedding a Tailscale node, because every host enumerates peers and announces itself to peers that answer on the TailCloud port. It needs an explicit protocol distinction (`role: "host"` vs `role: "client"`) and the mobile app must tolerate unsolicited tailnet requests by revealing only the `hello` marker. **UNCERTAIN:** requires prototype verification on both Android and iOS that inbound tailnet connections reach an app listener under the system Tailscale VPN and that background/suspended apps can be woken or found when foregrounded; host polling interval determines discovery latency.
  2. **Embedded node on mobile (`tsnet`/`libtailscale`).** The app embeds its own Tailscale node (see §6), giving it an in-process LocalAPI (`status`, `whois`) and its own tailnet IP/MagicDNS name; it can enumerate peers and verify callers identically to desktop. This is the most self-contained mobile option, but every app install becomes a separate tailnet node needing authorization, adds binary/runtime size, and gives the app a different identity from the phone's Tailscale app node. Consider as fallback if option 1 fails device testing or if mobile must act as a host.
  3. **App-level bootstrap/directory.** Host list learned from a link/QR code or from any known host's directory endpoint. Rejected for v1 as the primary mechanism because it is not zero-configuration; a directory endpoint on a known host can still be a useful cache fallback.
- **Host-side mobile caveat:** if a mobile app must **host** TailCloud (accept files/verify inbound users), the system mobile client gives it no `whois`, so it cannot verify connecting users/devices by tailnet identity alone. That requires either an embedded node or an app-level authorization layer; a strict "Tailscale identity only, no app accounts" rule therefore points to embedded node if mobile hosting is in v1 scope. **Recommendation:** make v1 mobile clients client-only unless the product explicitly accepts the embedded-node tradeoff.

---

## 5. Tailscale Services as an alternative

- **FACT — what they provide:** a Service is defined in the admin console with a MagicDNS name, a TailVIP, a resource definition and one or more backend hosts; the name/address stays stable when hosts move, and clients can reach it by MagicDNS name or VIP. Service hosts advertise with `tailscale serve --service=svc:<name>` or a Service config file; `tsnet` can use `Server.ListenService`; clients can list accessible Services with `tailscale service list [--json]`; LocalAPI exposes `/localapi/v0/services`. ([Tailscale Services docs](https://tailscale.com/docs/features/tailscale-services); [CLI docs](https://tailscale.com/docs/reference/tailscale-cli#service); [prior research §5](tailscale-transport-facts.md#5-discovery-how-devices-find-hostsservices-without-manual-ips-or-ports))
- **FACT — constraints that disqualify Services as the v1 zero-config mechanism:**
  - Service hosts must use a **tagged** identity; a device authenticated with a user account cannot be a Service host. ([Services docs, prerequisites](https://tailscale.com/docs/features/tailscale-services#prerequisites))
  - A Service must be **defined in the admin console** by an Owner/Admin/Network admin/IT admin, and hosts must be approved unless an auto-approval policy applies. ([Services docs, steps 1–3](https://tailscale.com/docs/features/tailscale-services#step-1-define-a-tailscale-service))
  - TCP is the only supported transport; Funnel is not supported for Services; Service hosts require Tailscale v1.86.0+ (or v1.87.x unstable). ([Services docs](https://tailscale.com/docs/features/tailscale-services); [prior research §5](tailscale-transport-facts.md#5-discovery-how-devices-find-hostsservices-without-manual-ips-or-ports))
  - Clients on Android/iOS cannot run `tailscale service list` (no CLI), and `/localapi/v0/services` is not available to third-party mobile apps through the system client. A mobile app could only use the Service MagicDNS name if it somehow already knew the Service name.
  - The reference host is a user-owned Omarchy laptop, not a tagged server; using Services would require changing its identity to tags, defining the Service, and approving the host. ([prior research §5 and reference-host cautions](tailscale-transport-facts.md#reference-host-conflicts-and-cautions-omarchy-laptop--windowsandroidlaptops))
- **FACT:** Service endpoint collection (`docs/features/services`) is an **alpha** admin-console monitoring view, not an application service-discovery API. ([prior research §5](tailscale-transport-facts.md#5-discovery-how-devices-find-hostsservices-without-manual-ips-or-ports); [endpoint collection docs](https://tailscale.com/docs/features/services))
- **Verdict:** Services are a good later option for a stable named service across redundant hosts and admin-managed deployments, but they violate TailCloud's "zero configuration for any Tailscale user" goal and do not solve mobile discovery. Do not use Services for v1.

---

## 6. Recommended v1 mechanism

**One-sentence recommendation:** keep TailCloud on the user's existing Tailscale node; make each desktop host listen on a fixed unprivileged TCP port bound to its Tailscale address with a tiny versioned hello endpoint; desktop clients discover hosts by enumerating local peers through LocalAPI `status` and probing that endpoint; hosts verify every connection and every caller's user/device identity by calling LocalAPI `whois` on the source address; mobile clients (which have no LocalAPI) use the same listener port with host-initiated probe/announcement for zero-config discovery, with embedded `tsnet`/`libtailscale` as the fallback if device testing shows that inbound listeners are unreliable.

### Host side (Windows/macOS/Linux)

1. Run as the user's TailCloud host process, using the existing system Tailscale node (no extra node/auth key).
2. Obtain the node's Tailscale IP(s) from LocalAPI `status` (`Self.TailscaleIPs`) and bind the host service only to those addresses on a fixed TCP port (e.g. `47800`). Do not bind to LAN interfaces.
3. Serve `GET /tailcloud/v1/hello` with the small JSON marker above; all other routes require Tailscale identity.
4. For each request, take the TCP source IP:port and call LocalAPI `GET /localapi/v0/whois?addr=<ip:port>` (via Unix socket on Linux/open-source macOS, named pipe on Windows, or TCP token proof on macOS GUI variants as available). Require a successful `whois`; use `UserProfile.LoginName` for the user and `Node.StableID`/`Node.Name`/`Node.Tags` for the device. Reject unknown/non-tailnet sources.
5. Use `whois` as the source of truth rather than trusting `Tailscale-User-*` headers. If later deployed behind Serve for TLS/browser access, bind the backend to localhost, rely on Serve's spoof-stripped headers for user login, and still call `whois` when device identity or tagged-device identity is required; use `--accept-app-caps` for per-feature permissions/tagged devices. Never expose private browsing through Funnel.
6. Do not require write access to `tailscaled`, Serve, Funnel, or admin-console policy. Read-only LocalAPI (`status`/`whois`) is enough on Linux and non-admin macOS; Windows gives read/write but TailCloud should use only reads.

### Discovery

- **Desktop clients:** LocalAPI `status` → online peers → probe `http://<MagicDNSName>:47800/tailcloud/v1/hello` with timeouts/concurrency; cache results; refresh on tailnet changes. Use `DNSName` (trim trailing dot) so MagicDNS and shared-in FQDNs work.
- **Mobile clients:** mobile app runs a listener on the same fixed port while active and answers `hello` with `role: "client"`; desktop hosts periodically probe online peers on that port and include their own host `hello` in the request (or a follow-up), letting the mobile app learn hosts without LocalAPI. Hosts verify the mobile caller with `whois`; the mobile app can verify a host's name/key via TLS cert if Serve/HTTPS is available or at least via the tailnet source address and returned node identity. Prototype this on Android and iOS before committing; if it is unreliable, switch mobile to an embedded `tsnet`/`libtailscale` node.
- **No manual addresses:** MagicDNS + `status` peer discovery + fixed port convention; no user-entered IPs or ports.

### Why not the alternatives

- **Serve-only discovery / HTTPS 443 path:** requires write access to `tailscaled` (operator/root), touches existing Serve config on the reference host (443/8443 already occupied), and does not solve mobile LocalAPI. Useful as an optional TLS/browser transport, not as the discovery base.
- **Tailscale Services:** tagged hosts + admin-console definition/approval + no Funnel + mobile cannot list; not zero-config (§5).
- **Taildrive:** alpha, file-sharing-specific, policy/grants, HTTP WebDAV; not a general service directory (§ prior research).
- **Public Funnel:** no Tailscale identity for visitors; only for tokenized public share links, never for private tailnet access.
- **mDNS/DNS-SD:** no documented tailnet multicast/SRV advertisement; MagicDNS only registers A/AAAA hostnames.

### Risks and open verification items

1. **Mobile inbound/background behavior is unverified** under the system Tailscale VPN on Android/iOS; host-initiated discovery may have latency or fail when the app is suspended. Prototype early; keep embedded `tsnet`/`libtailscale` as fallback. ([CLI docs](https://tailscale.com/docs/reference/tailscale-cli); [`paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L69-L76))
2. **Tailnet ACLs/firewalls may block the fixed port.** Default policy allows it, but restrictive tailnets may not; Windows/macOS firewall prompts may appear. Document the port and allow fallback to a Serve-mounted path/port for policy-constrained users.
3. **Probing all peers leaks TailCloud presence and adds traffic.** Any tailnet peer can see a probe on the fixed port; keep the hello response minimal, rate-limit probes, use short timeouts, and probe only when TailCloud is active. Do not scan beyond the tailnet peer list.
4. **LocalAPI stability and platform variance.** `status` and `whois` are stable Go client APIs, but raw `/localapi/v0/` paths are internal, CLI JSON is warned as changeable, and Windows/macOS proof mechanisms are platform-specific and partly undocumented for third parties. Pin a minimum Tailscale version, tolerate schema changes, and test each macOS variant (App Store vs Standalone vs open-source) and Windows fast-user-switching.
5. **macOS App Store sandbox / proof token uncertainty.** A sandboxed third-party app may not be able to use the GUI client's `sameuserproof`/`lsof` token path; the Standalone/open-source CLI or invoking the bundled CLI with `TAILSCALE_BE_CLI=1` is the better-supported route. Verify before shipping on the App Store variant.
6. **Identity scope:** `whois` covers tailnet source IPs only; Serve headers miss tagged devices and Funnel; public links still need app-level unguessable tokens/authorization. A mobile app acting as a **host** has no system-client `whois` and needs an embedded node or app-layer authorization.
7. **Self/local traffic and binding:** binding only to the Tailscale IP avoids LAN exposure, but local processes on the host may still reach that IP; treat same-node/local callers explicitly (e.g. local admin/owner) and don't let self-connections bypass policy. Refresh the bound address if the node's Tailscale IP changes (rare; node is stable, but recreated nodes change).
8. **Tagged/shared devices:** TailCloud should decide whether tagged devices (which have no `Tailscale-User-*` headers) and devices shared in from other tailnets are allowed; `whois` gives tags and node identity, but product policy must define authorization. MagicDNS for shared-in devices requires FQDN.

---

## 7. Live verification on the reference host (2026-12-28, read-only)

- **FACT (inspected live):** `/var/run/tailscale/tailscaled.sock` is a socket with mode `srw-rw-rw-` (`0666`), owned by `root:root`; `tailscale` is `/usr/sbin/tailscale` version `1.104.7`.
- **FACT (inspected live):** `tailscale status --json` returned `MagicDNSSuffix: "tail08cbc4.ts.net"`, `Self` with `DNSName: "user-lenovo-thinkpadt430s.tail08cbc4.ts.net."`, `TailscaleIPs` `["100.89.68.3", "fd7a:115c:a1e0::b63b:4406"]`, and peer entries including Android (`100.95.130.25`, `armor-x12-pro`) and Windows (`100.111.215.101`, `dell`, `DNSName: "dell.tail08cbc4.ts.net."`, `Online: true`).
- **FACT (inspected live):** as uid `1000` (`user`), HTTP requests over the Unix socket to `/localapi/v0/status?peers=false`, `/localapi/v0/whois?addr=100.89.68.3`, and `/localapi/v0/services` all returned JSON, confirming read access for a non-root local user on this host.
- **FACT (inspected live):** `tailscale debug prefs` showed `OperatorUser: "user"`; therefore this host's current user has write access too, and the read-only denial path was not exercised. Do not infer from this host that writes are allowed for ordinary users on default Linux installs.
- **FACT (inspected live):** `tailscale whois --json 100.111.215.101` returned `Node` (`StableID`, `Name`, `User`, `Addresses`, endpoints, `Hostinfo.OS: "windows"`) and `UserProfile` (`LoginName`, `DisplayName`, profile pic) — the exact node+user data a TailCloud host would use. Note CLI flag order: flags must precede the positional IP (`tailscale whois --json <ip>`).
- **FACT (inspected live):** `tailscale serve status --json` still shows the pre-existing 443 and 8443 HTTPS handlers; no change was made. `tailscale service list --json` returned `[]`.
- **NOT CHECKED:** Android/iOS LocalAPI absence on a physical device; Windows named-pipe access from a non-elevated process; macOS App Store/Standalone proof-token access from a third-party sandboxed app; inbound mobile listener behavior under system Tailscale VPN; ACL/firewall behavior for a custom port.

---

## 8. Sources

### Official Tailscale documentation

- [Tailscale CLI](https://tailscale.com/docs/reference/tailscale-cli) — platform availability (no CLI iOS/Android), macOS CLI bundling and `TAILSCALE_BE_CLI`, `status`, `whois`, `service`, `set --operator`
- [tailscaled daemon](https://tailscale.com/docs/reference/tailscaled) — platform differences, macOS variants, where tailscaled runs
- [Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve) — identity headers, spoofing removal, tagged/shared/Funnel behavior, app capabilities, limitations
- [Tailscale identity](https://tailscale.com/docs/concepts/tailscale-identity) — LocalAPI/whois flow, user vs tagged identity, Serve headers, app capabilities
- [MagicDNS](https://tailscale.com/docs/features/magicdns) — FQDN format, search domains, shared-in full names, renaming
- [Tailscale Services](https://tailscale.com/docs/features/tailscale-services) — tagged hosts, admin definition/approval, `--service`, access, limitations
- [tsnet](https://tailscale.com/docs/features/tsnet) — embedded node, userspace stack, Listen/ListenService
- [Install Tailscale on Android](https://tailscale.com/docs/install/android), [Install Tailscale on iOS](https://tailscale.com/docs/install/ios) — VPN configuration prompts
- [Taildrive](https://tailscale.com/docs/features/taildrive) — HTTP-over-WireGuard precedent
- [Endpoint collection (alpha)](https://tailscale.com/docs/features/services)

### Tailscale GitHub source at commit `b3c6c81757947c70eb17104a2c5403dfbf3580a5`

- [Default paths and Windows protected pipe prefix — `paths/paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L24-L93)
- [Windows named pipe listener, DACL and client impersonation — `safesocket/pipe_windows.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/pipe_windows.go#L23-L165)
- [Unix socket permissions — `safesocket/unixsocket.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/unixsocket.go#L45-L91)
- [Peer-credential platforms — `safesocket/safesocket.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket.go#L148-L193)
- [macOS proof files, tokens and CLI discovery — `safesocket/safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L94-L121), [`#L303-L356`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L303-L356), [`#L418-L507`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L418-L507)
- [LocalAPI permissions and connection identity — `ipn/ipnserver/server.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L249-L287), [`#L336-L355`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L336-L355)
- [Read-only/operator/local-admin logic — `ipn/ipnauth/ipnauth.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnauth/ipnauth.go#L158-L225)
- [Windows active-user gate — `ipn/ipnlocal/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/local.go#L5172-L5210)
- [LocalAPI handler map, permission flags and read/write checks — `ipn/localapi/localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L73-L99), [`#L216-L223`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L216-L223), [`#L311-L339`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L311-L339), [`#L559-L598`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L559-L598), [`#L847-L862`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L847-L862), [`#L1758-L1771`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L1758-L1771), [`#L1941-L1953`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L1941-L1953)
- [LocalAPI Serve/Funnel authorization — `ipn/localapi/serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/serve.go#L26-L135)
- [Go Local client maturity, socket selection, WhoIs and Status — `client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L5-L11), [`#L105-L155`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L105-L155), [`#L352-L361`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L352-L361), [`#L781-L801`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L781-L801)
- [Serve identity headers and spoof stripping — `ipn/ipnlocal/serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L1214-L1335)
- [Status JSON types — `ipn/ipnstate/ipnstate.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnstate/ipnstate.go#L33-L92)
- [UserProfile fields — `tailcfg/tailcfg.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/tailcfg.go#L325-L337)
- [tsnet iOS framework executable fallback — `tsnet/tsnet.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tsnet/tsnet.go#L934-L955)

### Embedded/mobile libraries

- [tailscale/libtailscale README](https://github.com/tailscale/libtailscale#readme) — C library embedding Tailscale in userspace
- [TailscaleKit Swift package README](https://github.com/tailscale/libtailscale/blob/main/swift/README.md) — macOS/iOS framework, auth key or interactive auth, URLSession extension
- [tailscale-android `libtailscale/localapi.go`](https://github.com/tailscale/tailscale-android/blob/main/libtailscale/localapi.go#L26-L45) — in-process `App.CallLocalAPI` Kotlin bridge
- [libtailscale C status bridge](https://github.com/tailscale/libtailscale/blob/main/tailscale.go#L654-L707) — `TsnetStatusJSON` via in-memory LocalAPI; comment notes iOS suspension behavior

### Local CLI commands used

- `/usr/sbin/tailscale version` → `1.104.7`
- `tailscale status --json`, `tailscale status --help`
- `tailscale whois --json 100.111.215.101`, `tailscale whoami --json`, `tailscale whois --help`
- `tailscale serve status --json`, `tailscale service list --json`
- `tailscale debug prefs`
- `curl --unix-socket /var/run/tailscale/tailscaled.sock -H 'Host: local-tailscaled.sock' http://local-tailscaled.sock/localapi/v0/{status,whois,services}`
- `ls -l /var/run/tailscale/tailscaled.sock`, `id`
