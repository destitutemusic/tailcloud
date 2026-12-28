# Taildrive as a consumer-app file-access layer on five platforms

**Date:** 2026-12-28
**Issue:** [#5 — Research Taildrive as the tailnet file-access layer](https://github.com/destitutemusic/tailcloud/issues/5)
**Status:** Research notes, not decisions. No stack or architecture is selected here.
**Companion to:** [`docs/research/tailscale-transport-facts.md`](tailscale-transport-facts.md). That file already covers the generic Tailscale transport, Funnel, Serve, identity, discovery and Linux host facts; this file goes deeper on Taildrive's consumer-app integration questions and does not repeat those sections.

## Short answer

- **Taildrive can plausibly carry a desktop-hosted, single-tailnet file-browsing v1 only if the app treats it as an optional tailnet file backend, not as the whole product.** It cannot be a zero-config default for "any Tailscale user" because enabling sharing/access and any per-share grant require a tailnet-policy edit by an Owner/Admin/Network admin, and there is no LocalAPI or CLI path to change policy.
- **A 5-platform consumer v1 can use Taildrive as a client on all five platforms** (native WebDAV client in the app, or the OS mount documented per platform), but **hosts can share only on Linux, macOS and Windows**; iOS and Android are access-only. A browser/webview cannot be the WebDAV client.
- **The hard parts are policy onboarding, coarse static grants, HTTP-only transport, mobile-host exclusion, alpha-quality platform bugs, and OS HTTP restrictions on iOS/Android.** The recommended fallback if those are unacceptable is an app-owned file service over the tailnet behind Serve (with app-level auth), using Taildrive as an interop/mount option. See [§6](#6-fallback-if-taildrive-cannot-carry-v1).

## Scope and method

- **Question:** what does a consumer app on Windows, macOS, Linux, Android and iOS have to do to use Taildrive? Cover policy enablement and grants (automation vs admin console), per-OS access paths, in-app browser read/write, alpha limits (shared-in devices, file names, performance), and fallback.
- **Primary sources:**
  - Official Tailscale docs under `https://tailscale.com/docs/...` (fetched as the site's `.md` versions where available; the Taildrive page is dated "Last validated Jan 5, 2026").
  - Tailscale source at commit `b3c6c81757947c70eb17104a2c5403dfbf3580a5` (current `tailscale/tailscale` `main` on 2026-12-28) and the vendored WebDAV fork `tailscale/xnet` at commit `8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a` (pinned by `go.mod` in that Tailscale commit).
  - First-party Tailscale GitHub issue reports, labelled as issue reports rather than documented guarantees.
  - Platform/vendor docs and standards: Microsoft Learn (WebClient/WebDAV redirector), Apple Developer Documentation (App Transport Security), Android Developers (network security configuration), WHATWG Fetch, W3C Mixed Content and Secure Contexts.
  - Local `tailscale` CLI on this Linux host: `/usr/sbin/tailscale version` → `1.104.7` (commit `fb3b9b2964ace04490fbd65d4f26a0eaf362131f-dirty`). Read-only checks only; **no tailnet policy, Serve/Funnel, host setting or service was changed.**
- **Labels:** **FACT** = verified from a cited primary source; **UNCERTAIN** = sources conflict or only imply; **COULD NOT VERIFY** = not found in the sources checked. Absence of a documented limit is not proof that no limit exists.

---

## 1. What Taildrive is, in app terms

- **FACT:** Taildrive is **alpha**; it persistently shares folders with other users and devices on a tailnet. Since Tailscale **1.64.0**, every connected client includes a WebDAV server at `100.100.100.100:8080`. Every share has the global path `/<tailnet>/<machine>/<share>`. ([Taildrive docs, "How it works"](https://tailscale.com/docs/features/taildrive#how-it-works); local `tailscale drive --help` marks `share`/`rename`/`unshare`/`list` `[ALPHA]`)
- **FACT:** The server component exists only on **Linux, macOS and Windows**; **iOS and Android can access but cannot share** directories. (The docs also document sharing on Synology DSM 7, which is a Linux-based NAS.) ([Taildrive docs, "Configure Taildrive"](https://tailscale.com/docs/features/taildrive#configure-taildrive); [Synology section](https://tailscale.com/docs/features/taildrive#synology))
- **FACT:** Access is **HTTP, not HTTPS**, at `http://100.100.100.100:8080`; the docs state it is still encrypted inside Tailscale's WireGuard tunnels, and some Android WebDAV clients that require `https` will not work. ([Taildrive docs, macOS access note](https://tailscale.com/docs/features/taildrive#macos); [Android section](https://tailscale.com/docs/features/taildrive#android); [open FR for HTTPS](https://github.com/tailscale/tailscale/issues/16479))
- **FACT:** `100.100.100.100` (Quad100) is a **device-local** service address; other devices cannot reach your device via Quad100. The local client intercepts Quad100 and serves/proxies the WebDAV endpoint locally. ([Quad100 docs](https://tailscale.com/docs/reference/quad100); [netstack interception](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/netstack.go#L21-L36); [`handleDriveConn`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/local.go#L6261-L6268))
- **FACT:** Shares point at existing local directories **in place**; no import/copy step is documented. Share creation stats the path and rejects non-directories. ([`serveShares` PUT path validation](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi_drive.go#L54-L70); [`FileServer` serves `webdav.Dir(path)`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/fileserver.go#L103-L108))
- **FACT:** Access is gated by tailnet identity, not app accounts or WebDAV credentials. The docs state "No credentials are needed, since Taildrive uses your Tailscale identity to determine your permissions"; any client-required username/password may be filled with dummy values. ([Taildrive docs, Synology access](https://tailscale.com/docs/features/taildrive#synology); [Android section](https://tailscale.com/docs/features/taildrive#android))
- **FACT — two policy gates:**
  - `nodeAttrs` `drive:share` lets a node share; `drive:access` lets a node access shares. ([Taildrive docs, "Add `nodeAttrs`"](https://tailscale.com/docs/features/taildrive#add-nodeattrs-to-enable-taildrive-on-devices); [`DriveSharingEnabled`/`DriveAccessEnabled`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive_tomove.go#L18-L30); [`nodecap.TaildriveShare`/`TaildriveAccess`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/nodecap/nodecap.go#L185-L190))
  - Grants using app capability `tailscale.com/cap/drive` with `shares` names/`*` and `access` `ro`/`rw`. Access is deny-by-default. ([Taildrive docs, "Define sharing permissions"](https://tailscale.com/docs/features/taildrive#define-sharing-permissions); [`ParsePermissions`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote_permissions.go#L35-L65))
- **FACT — how a client resolves a share:** The local filesystem lists remote peers that are online, have reachable PeerAPI, and have granted this node `tailscale.com/cap/drive-sharer`. If the local node lacks `drive:access`, no remotes are listed and connections to Quad100:8080 are closed. The sharing host requires `drive:share` and checks the requester's `tailscale.com/cap/drive` grant before serving. ([`driveRemoteSource.Remotes`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive.go#L340-L397); [`handleDriveConn`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/local.go#L6261-L6268); [`handleServeDrive`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/peerapi_drive.go#L26-L90); [`peercap.Taildrive`/`TaildriveSharer`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/peercap/peercap.go#L44-L50))
- **FACT — identity/OS permissions at the share:** Everyone who accesses a share connects "as if they are using your local machine user": they can read what that user can read, and created files are owned by that user. On Unix the share records the local user (`As`); `sudo -u <user> tailscale drive share ...` chooses a different user. ([Taildrive docs, grant example note](https://tailscale.com/docs/features/taildrive#define-sharing-permissions); [`drive.Share.As`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote.go#L31-L45); local `tailscale drive --help`)
- **FACT — browser vs WebDAV methods:** The Taildrive file server is a WebDAV handler supporting `OPTIONS`, `GET`, `HEAD`, `POST`, `DELETE`, `PUT`, `MKCOL`, `COPY`, `MOVE`, `LOCK`, `UNLOCK`, `PROPFIND`, `PROPPATCH`. `GET` on a directory returns `405 Method Not Allowed`; directory listing requires `PROPFIND`. ([xnet `webdav.go` method switch](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L43-L71); [`handleGetHeadPost` directory check](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L208-L213))

---

## 2. Enabling Taildrive for an ordinary user's tailnet: what the app can automate, what needs the admin console

### 2.1 What must be done by a tailnet administrator

- **FACT:** Editing the tailnet policy file requires being an **Owner, Admin, or Network admin**. Policies are edited via the admin console's Access controls page, GitOps for Tailscale, or the Tailscale API. ([Edit access control policies](https://tailscale.com/docs/features/tailnet-policy-file/manage-tailnet-policies); [User roles](https://tailscale.com/docs/reference/user-roles))
- **FACT:** There is **no Tailscale CLI or LocalAPI command to add `nodeAttrs` or grants**. The documented mechanisms are the admin console, GitOps and the API. The local CLI only exposes `tailscale drive share/rename/unshare/list` for local share management; the Taildrive docs' two configuration steps both say "Edit your policy file". ([Tailscale CLI reference, drive](https://tailscale.com/docs/reference/tailscale-cli#drive); [Taildrive docs, "Configure Taildrive"](https://tailscale.com/docs/features/taildrive#configure-taildrive); [Edit access control policies](https://tailscale.com/docs/features/tailnet-policy-file/manage-tailnet-policies))
- **FACT:** For an ordinary personal tailnet the user is often the Owner (the docs say the Owner "is likely the first user who installed Tailscale"), so they can make the edit themselves in the admin console. A Member on a shared/company tailnet cannot. ([User roles, Owner](https://tailscale.com/docs/reference/user-roles#owner); [User roles, Member](https://tailscale.com/docs/reference/user-roles))
- **FACT — API alternative (not zero-config):**
  - The API exposes `GET /api/v2/tailnet/{tailnet}/acl` and `POST /api/v2/tailnet/{tailnet}/acl`. Trust-credential scope `policy_file:read` covers read/validate; scope `policy_file` covers read/validate/modify. Both require additional `devices:posture_attributes` + `devices:core:read` scopes. ([Trust credentials, scopes](https://tailscale.com/docs/reference/trust-credentials); [Tailscale API auth](https://tailscale.com/docs/reference/tailscale-api))
  - Generating an API access token requires being an Owner, Admin, IT admin or Network admin; plain access tokens expire after 1–90 days. Trust credentials (OAuth client secret / federated identity) are the delegated alternative. ([Tailscale API](https://tailscale.com/docs/reference/tailscale-api); [Trust credentials](https://tailscale.com/docs/reference/trust-credentials))
  - The policy update endpoint takes the **whole policy file** and fully replaces the existing one; `If-Match` with an ETag prevents clobbering concurrent edits. ([Tailscale public API doc snapshot, "Update policy file"](https://github.com/tailscale/tailscale/blob/v1.68.0/publicapi/tailnet.md#update-policy-file)) **UNCERTAIN:** the current API docs are hosted interactively at `tailscale.com/api-docs`, which was not machine-readable here; verify the replacement/`If-Match` wording against the current API console before building automation.
  - **Assessment:** an app could offer an optional "connect a Tailscale API token/OAuth credential" flow for advanced users, but asking a consumer to mint a policy-writing token and then rewriting a tailnet-wide document is high-friction and high-blast-radius. The realistic consumer path is **guided manual policy setup in the admin console** (app detects missing caps and deep-links to `https://console.tailscale.com/admin/acls`).

### 2.2 What the app can do locally via CLI/LocalAPI

- **FACT:** Local share management is available through:
  - CLI: `tailscale drive share <name> <path>`, `rename`, `unshare`, `list`. ([Taildrive docs](https://tailscale.com/docs/features/taildrive#sharing-and-accessing-folders-with-taildrive); local `tailscale drive --help`)
  - LocalAPI: `GET/PUT/POST/DELETE /localapi/v0/drive/shares` and `PUT /localapi/v0/drive/fileserver-address`. The CLI calls these through the Go client. ([LocalAPI registration and `serveShares`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi_drive.go#L20-L140); [`DriveShareSet` etc.](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L1583-L1645))
- **FACT:** These client methods are explicitly marked **"not considered a stable API and subject to change between releases"**, and LocalAPI paths are described as internal implementation details. ([`client/local/local.go` DriveShare* comments](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L1583-L1645); [LocalAPI path comment](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L318-L330))
- **FACT:** The `drive/shares` handler rejects all methods if the node lacks `drive:share` (`403`, with a "please add the attribute … to this node in your ACLs' nodeAttrs" message). That is why `tailscale drive list` fails on a node that merely has Tailscale installed. Local share CRUD is therefore unavailable until the tailnet policy grants `drive:share`. ([`serveShares`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi_drive.go#L48-L52))
- **FACT — local privileged access:** LocalAPI write permission is granted to root, the daemon's own UID (when non-root), the configured `--operator` user, or a local admin (macOS admin group; on Linux only root). Windows does not use this mechanism and has a "different last-user-wins auth model". ([`Permissions`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L210-L223); [`IsReadonlyConn`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnauth/ipnauth.go#L166-L210))
- **FACT — current source caveat (open issue):** `serveShares` and `serveDriveServerAddr` do **not** check `h.PermitWrite` themselves, unlike other mutating LocalAPI handlers. Issue [#21492](https://github.com/tailscale/tailscale/issues/21492) tracks this and reports that an unprivileged local user can PUT/DELETE shares when `drive:share` is enabled; the LocalAPI socket was mode `0666` on this Linux host (live check). **Do not treat local-OS permissions as a security boundary for share management, and do not build on unprivileged access—expect it to be fixed.**
- **FACT — persistence and notification:** Shares are stored in tailscaled profile prefs as `prefs.DriveShares` and written via `setPrefsNoPermCheck`; the Mac application process is notified over the IPN bus of share changes, and the file server is updated with the new share list. ([`driveSetSharesLocked`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive.go#L241-L269); [`ipn.Prefs.DriveShares`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/prefs.go#L321-L323); [issue #21492 description of persistence](https://github.com/tailscale/tailscale/issues/21492))
- **FACT — detecting state:** The app can read `tailscale status --json` or LocalAPI `status` to inspect the node's capabilities (`Self.CapMap`/`Capabilities`) and peers; if `drive:share`/`drive:access` are absent the app can show onboarding. The local host's status JSON did **not** include either drive capability (live check). ([Tailscale CLI status](https://tailscale.com/docs/reference/tailscale-cli#status); [source `SelfHasCap` usage](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive_tomove.go#L18-L30))
- **FACT — misleading CLI hint:** on this host `tailscale drive list` as a non-root user printed the policy error followed by "Use 'sudo tailscale drive list'… set --operator". Tailscale issue [#22502](https://github.com/tailscale/tailscale/issues/22502) explains the CLI adds the sudo/operator hint to any LocalAPI 403, even when the real cause is missing `drive:share`. Don't use that hint as a diagnosis.

### 2.3 Which process actually reads the files on the sharing host

This matters for a third-party desktop host app: Taildrive's file serving is done by the Tailscale client, not by TailCloud.

- **FACT:** On non-sandboxed Unix (Linux, open-source/standalone macOS), `AllowShareAs()` is true and tailscaled runs a per-user `tailscaled serve-taildrive` subprocess for each share owner, switching users with `sudo -u` or `su`. If neither command is available and the current user is root, it fails (`assertNotRoot`). ([`doAllowShareAs` Unix](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote_unix.go#L8-L16); [`SetShares` user servers](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/remote_impl.go#L69-L114); [`userServer.run`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/remote_impl.go#L324-L365))
- **FACT:** On non-Unix (Windows) and sandboxed macOS, `AllowShareAs()` is false; Taildrive uses a **file server running in the Tailscale GUI app** as the unprivileged GUI user. The GUI registers its `secretToken|address` with tailscaled via `PUT /localapi/v0/drive/fileserver-address`. ([`doAllowShareAs` non-Unix](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote_nonunix.go#L7-L13); [`FileSystemForRemote` comment](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote.go#L84-L100); [`DriveSetServerAddr` comment](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L1577-L1590))
- **FACT:** On sandboxed macOS, the share carries `BookmarkData` (a security-scoped bookmark) so the GUI can retain access to a user-picked folder across restarts; a `Share` with a path but no bookmark from a flow outside the GUI is a **likely** problem in the sandboxed build. **UNCERTAIN:** whether a third-party app can add a working share through LocalAPI on the sandboxed App Store Tailscale build, and whether the GUI must have `File Sharing` enabled for its file server to pick up LocalAPI-added shares, is not documented or tested here. ([`Share.BookmarkData`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote.go#L42-L58); [Taildrive macOS note](https://tailscale.com/docs/features/taildrive#macos))
- **FACT — Linux packaging dependency:** the source falls back between `sudo -n -u` and `su`; issue reports document failures when `su` is missing ([#16093](https://github.com/tailscale/tailscale/issues/16093)) or `sudo` is missing (e.g. OpenWrt, [#22413](https://github.com/tailscale/tailscale/issues/22413), closed). The docs example output shows shares `as root` on Linux. ([Taildrive Linux list example](https://tailscale.com/docs/features/taildrive#linux); [issue #16093](https://github.com/tailscale/tailscale/issues/16093))
- **FACT — macOS first-party sharing UI is hidden:** the Tailscale client hides **File Sharing** because Taildrive is alpha; showing it requires a terminal `defaults write` command (different for App Store vs `tailscale.com` download), then restarting the app and using the GUI's +/− list. The docs do not document a macOS CLI sharing flow. ([Taildrive docs, macOS sharing](https://tailscale.com/docs/features/taildrive#macos))
- **FACT — Windows sharing:** docs use PowerShell `tailscale drive share`; the `as` column is blank. Combined with the source above, the Tailscale GUI must be running to serve the files on Windows. ([Taildrive docs, Windows](https://tailscale.com/docs/features/taildrive#windows); [`doAllowShareAs` non-Unix](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote_nonunix.go#L7-L13))

**Automation bottom line:** with `drive:share` already in policy, a native app can create/rename/remove/list shares via `tailscale drive` or LocalAPI on Linux/Unix with local write permission; on Windows the CLI path is documented (GUI client needed for file serving); on macOS the documented path is the GUI after enabling the hidden setting, and sandboxed-bookmark automation is unverified. None of this enables Taildrive itself or grants peer access—those are policy edits.

---

## 3. How each OS reaches Taildrive

Common facts for every platform:

- **FACT:** Connect to `http://100.100.100.100:8080`; the server exposes `/<tailnet>/<machine>/<share>`. `Tailscale must be running` on the accessing device; the sharing device must also be online. ([Taildrive docs](https://tailscale.com/docs/features/taildrive#how-it-works); [note repeated in every OS tab](https://tailscale.com/docs/features/taildrive#macos); [`Remotes` online/PeerAPI checks](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive.go#L366-L390))
- **FACT:** No credentials: Tailscale identity + grants decide access; HTTP is inside WireGuard. ([Taildrive docs](https://tailscale.com/docs/features/taildrive#synology); [Android note](https://tailscale.com/docs/features/taildrive#android))
- **FACT — own-host caveat:** the local client's remote list iterates **peers only** (`cn.Peers()`), not self. Open issue [#15778](https://github.com/tailscale/tailscale/issues/15778) reports that a machine does not see its own shares in the Taildrive view. **UNCERTAIN:** whether any path lists self-shares today; the source's `Remotes()` suggests not. ([`Remotes`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive.go#L346-L355); [issue #15778](https://github.com/tailscale/tailscale/issues/15778))

### 3.1 Windows

- **FACT (documented OS access):** Map a network drive in File Explorer to `http://100.100.100.100:8080`: This PC → Map network drive → "Connect to a Web site…" → custom network location → enter `http://100.100.100.100:8080`, leave username/password blank. Shares appear under tailnet → device → share. ([Taildrive docs, Windows access](https://tailscale.com/docs/features/taildrive#windows))
- **FACT (size limit):** Windows limits WebDAV files to **50 MB** by default via the WebClient service's `FileSizeLimitInBytes` under `HKLM\SYSTEM\CurrentControlSet\Services\WebClient\Parameters`; the docs' registry change sets `4294967295` (4 GB, the maximum). Microsoft confirms the WebDAV Redirector's default is 50,000,000 bytes and that this is a WebClient-service limit. ([Taildrive docs, Windows](https://tailscale.com/docs/features/taildrive#windows); [Microsoft: Using the WebDAV Redirector](https://learn.microsoft.com/en-us/iis/publish/using-webdav/using-the-webdav-redirector))
- **FACT/assessment — app implication:** the 50 MB limit belongs to the Windows **WebClient/WebDAV redirector service**, not to Taildrive and not to a general HTTP/WebDAV client library. **Assessment (inference, not documented by Tailscale):** a TailCloud Windows app that implements its own WebDAV HTTP client is not subject to that 50 MB redirector cap; only the OS "Map network drive" path is. Verify on Windows before relying on it. ([Microsoft WebDAV Redirector](https://learn.microsoft.com/en-us/iis/publish/using-webdav/using-the-webdav-redirector); [Taildrive docs](https://tailscale.com/docs/features/taildrive#windows))
- **FACT — sharing host:** PowerShell `tailscale drive share <name> <path>`; `as` column blank; file access happens through the Tailscale GUI process (source §2.3). ([Taildrive docs, Windows](https://tailscale.com/docs/features/taildrive#windows); [`doAllowShareAs` non-Unix](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote_nonunix.go#L7-L13))

### 3.2 macOS

- **FACT (documented OS access):** Finder → Go → Connect to Server (`⌘K`) → `http://100.100.100.100:8080`; accept the "Unsecured Connection" prompt; choose **Guest** with no password; Finder shows tailnet → device → share. ([Taildrive docs, macOS access](https://tailscale.com/docs/features/taildrive#macos))
- **FACT (sharing):** Tailscale client Settings → File Sharing; hidden by default while alpha. Unhide with:
  - App Store: `defaults write io.tailscale.ipn.macos FileSharingConfiguration -string show`
  - tailscale.com download: `defaults write /Users/$(whoami)/Library/Preferences/io.tailscale.ipn.macsys.plist FileSharingConfiguration show`
  Then restart Tailscale, use **Choose Shared Folders**, `+` to add, double-click name to rename, `−` to remove. ([Taildrive docs, macOS sharing](https://tailscale.com/docs/features/taildrive#macos))
- **FACT:** sandboxed macOS uses the GUI file server + security-scoped bookmark data; standalone macOS uses per-user `serve-taildrive` subprocesses (source §2.3). ([`doAllowShareAs` Unix](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote_unix.go#L8-L16); [`Share.BookmarkData`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote.go#L42-L58))
- **UNCERTAIN:** third-party macOS-app automation of share creation is not documented; sandboxed permission/bookmark behavior and whether the GUI must be open are unresolved (§2.3).

### 3.3 Linux

- **FACT (documented OS access):** mount the Taildrive server with `davfs2`, e.g. `sudo mount -t davfs http://100.100.100.100:8080 /mount/tailscale`. ([Taildrive docs, Linux access](https://tailscale.com/docs/features/taildrive#linux))
- **FACT (sharing):** `tailscale drive share <name> <path>`, `rename`, `unshare`, `list`; `list` shows `name / path / as` and the local sharing user. ([Taildrive docs, Linux](https://tailscale.com/docs/features/taildrive#linux))
- **FACT:** sharing on a host with `tailscaled` as root requires `sudo` or `su` to launch the per-user `serve-taildrive` subprocess; minimal distros without them fail. ([`userServer.run`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/remote_impl.go#L327-L365); [issue #16093](https://github.com/tailscale/tailscale/issues/16093))
- **FACT:** a headless/Linux host can serve without an OS mount—the sharing side only needs `tailscaled` + `tailscale drive share`; the accessing side can be an app's own WebDAV client.

### 3.4 iOS

- **FACT (documented OS access):** Taildrive is a location in the **Files** app: Browse → Tailscale → Turn On permission on first use; shows tailnet → device → share; folders can be favorited; apps that integrate with iOS Files can read and write shared folders. **Sharing from iOS is not supported.** ([Taildrive docs, iOS](https://tailscale.com/docs/features/taildrive#ios))
- **FACT — third-party app direct HTTP is not documented:** Tailscale docs only document the Files provider on iOS, not direct `http://100.100.100.100:8080` calls from an app. **UNCERTAIN/untested.**
- **FACT — ATS constraint if the app uses `URLSession`/WKWebView to call the HTTP endpoint:** App Transport Security requires HTTP connections through the URL Loading System to use HTTPS by default; cleartext loads are blocked unless configured via `NSAppTransportSecurity` exceptions (`NSExceptionDomains` with `NSExceptionAllowsInsecureHTTPLoads`, etc.). On iOS 17+/macOS 14+, ATS no longer allows IP-address connections by default and requires adding the IP/CIDR to `NSExceptionDomains`; `NSAllowsLocalNetworking` covers unqualified/`.local`/IP local resources but Apple's note says to add IP addresses/CIDRs in `NSExceptionDomains` for iOS 17+. Therefore an app talking to `http://100.100.100.100:8080` must configure an ATS exception for `100.100.100.100` (or use the Files provider instead). ([Apple: NSAppTransportSecurity](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity); [Apple: NSExceptionDomains](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity/nsexceptiondomains); [Apple: NSAllowsLocalNetworking](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity/nsallowslocalnetworking))
- **FACT — known open iOS bugs:** creating a directory inside a share from iOS fails ("feature is not supported") ([#14499](https://github.com/tailscale/tailscale/issues/14499)); Files app Tailscale location can be stuck on "Authentication Required" ([#22008](https://github.com/tailscale/tailscale/issues/22008)). Also older report of directory listing looping back to root ([#13488](https://github.com/tailscale/tailscale/issues/13488), open as of search). These are issue reports, not docs commitments.

### 3.5 Android

- **FACT (documented OS access):** no built-in mount; use a WebDAV-compatible file browser from the Play Store. Some explorers require `https` and **will not work** because Taildrive is HTTP-only; if username/password is required, any value works. Docs' example is Material Files: WebDAV server, host `100.100.100.100`, port `8080`, path empty, protocol **HTTP**, authentication **None**. **Sharing from Android is not supported.** ([Taildrive docs, Android](https://tailscale.com/docs/features/taildrive#android))
- **FACT — Android network-security constraint for an app's own HTTP client:** starting with Android 9 (API 28), cleartext HTTP is **disabled by default** for apps targeting API 28+; apps must opt in (network security config `cleartextTrafficPermitted="true"` for the destination/base config). Android 17 further deprecates `android:usesCleartextTraffic` and will require network security configuration for granular exceptions. ([Android: Network security configuration](https://developer.android.com/privacy-and-security/security-config); [Android 17 behavior changes](https://developer.android.com/about/versions/17/behavior-changes-all))
- **FACT — known open Android bug:** Tailscale Android app-based split tunneling in **INCLUDE** mode breaks Taildrive access to a share hosted on another node with HTTP 502 (top-level enumeration works; EXCLUDE mode works); reproduced with Material Files, Voyager and curl/Termux. ([#20975](https://github.com/tailscale/tailscale/issues/20975))
- **FACT/assessment — app option:** a TailCloud Android app can either rely on a third-party WebDAV app (docs' path), or embed its own HTTP/WebDAV client with a cleartext exception. The latter is not documented by Tailscale and was not tested here. ([Taildrive docs, Android](https://tailscale.com/docs/features/taildrive#android); [Android network security configuration](https://developer.android.com/privacy-and-security/security-config))

### 3.6 Cross-platform app implementation note

- **FACT:** The WebDAV server exposes standard WebDAV methods and requires `PROPFIND` for listings; it supports Basic-less access (any credentials) and sends `Allow`, `DAV: 1, 2`, `MS-Author-Via: DAV` on `OPTIONS`. ([xnet `webdav.go`](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L43-L71); [`handleOptions`](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L173-L193))
- **Assessment:** a single native WebDAV client library (HTTP + XML PROPFIND/PROPPATCH, etc.) in the app, pointed at `http://100.100.100.100:8080/`, is the most portable way to use Taildrive on all five platforms; it avoids Finder/Explorer/Files/davfs2/third-party-browser differences and the Windows WebClient 50 MB cap. It still needs Tailscale running and `drive:access`, plus ATS/cleartext exceptions on iOS/Android.

---

## 4. Can an in-app browser read and write shares?

**No, not directly and reliably.** A browser/WebView page should not be used as the Taildrive WebDAV client. Evidence:

- **FACT — WebDAV semantics:** listing a directory requires `PROPFIND`; a plain `GET` on a directory returns `405`. The server also expects WebDAV methods (`MKCOL`, `COPY`, `MOVE`, `LOCK`, `PROPPATCH`, etc.) for writes. ([xnet `webdav.go`](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L43-L71); [`handleGetHeadPost`](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L195-L214))
- **FACT — no CORS support:** the WebDAV `OPTIONS` response sets only `Allow`, `DAV`, `MS-Author-Via`; no `Access-Control-Allow-Origin`/`Access-Control-Allow-Methods` headers are emitted anywhere in the xnet WebDAV handler. ([`handleOptions`](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L173-L193)) Cross-origin browser fetches therefore fail the CORS check; non-safelisted methods (e.g. `PROPFIND`, `DELETE`, `MKCOL`) require a successful preflight, which this server does not answer. ([WHATWG Fetch: CORS protocol](https://fetch.spec.whatwg.org/#cors-protocol), [CORS-preflight fetch](https://fetch.spec.whatwg.org/#cors-preflight-fetch), [CORS-safelisted method](https://fetch.spec.whatwg.org/#cors-safelisted-method))
- **FACT — Tailscale actively rejects browser-origin requests to PeerAPI and LocalAPI:** PeerAPI rejects requests with `Origin` or `Referer`; the local Taildrive proxy strips `Origin`/`Referer` before forwarding, explicitly because "peerapi does not like" them. LocalAPI rejects any request with `Origin`/`Referer` or non-local Host. ([`validatePeerAPIRequest`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/peerapi.go#L328-L336); [`driveTransport.RoundTrip`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive.go#L481-L486); [`localapi.Handler.ServeHTTP`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L247-L256))
- **FACT — mixed content if the UI is HTTPS:** `http://100.100.100.100:8080` is not a potentially trustworthy URL (only loopback `127.0.0.0/8`/`::1`/localhost and other secure origins are), so an HTTPS app page or WebView cannot fetch it; Fetch/Mixed Content block such requests. ([W3C Mixed Content §4.4](https://w3c.github.io/webappsec-mixed-content/#should-block-fetch); [W3C Secure Contexts §3.1](https://w3c.github.io/webappsec-secure-contexts/#is-origin-trustworthy); [WHATWG Fetch](https://fetch.spec.whatwg.org/))
- **FACT — localhost UI still cross-origin:** if the app serves its UI on `http://localhost:<port>`, `http://100.100.100.100:8080` is a different origin and still requires CORS; the absence of `Access-Control-Allow-Origin` blocks JS from reading responses (even GET).
- **Assessment — viable workarounds:**
  1. Use a **native HTTP/WebDAV client** in the app (preferred; handles `PROPFIND`, streaming, retries, progress, ATS/cleartext configuration).
  2. If a WebView UI is desired, put a **small app-local backend** (e.g. on `http://127.0.0.1:<port>`) that proxies WebDAV and exposes a same-origin app API; loopback is potentially trustworthy, and this lets the app add its own auth and normalize errors.
- **COULD NOT VERIFY:** actual behavior in a specific iOS WKWebView/Android WebView/desktop WebView was not tested; conclusions are derived from the server source and web-platform standards.

---

## 5. Alpha limits that hit a consumer app

### 5.1 Platform and cross-tailnet limits

- **FACT:** Taildrive is alpha; **1.64.0+** required on clients; **iOS/Android cannot share** (access only); server component documented on Linux/macOS/Windows (plus Synology DSM 7). Both sides need Tailscale running; remote hosts must be online with reachable PeerAPI. ([Taildrive docs](https://tailscale.com/docs/features/taildrive#how-it-works); [`Remotes`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive.go#L366-L390))
- **FACT:** A device **shared into** your tailnet cannot access Taildrive folders in your tailnet; a device shared to another tailnet cannot access that tailnet's Taildrive folders. Taildrive is **tailnet-only**—there is no public-link/Funnel sharing path in it. ([Taildrive docs, Limitations](https://tailscale.com/docs/features/taildrive#limitations))
- **FACT:** Taildrive shares are per-node and per-tailnet; changing machine/tailnet names changes the `/tailnet/machine/share` path (the path is composed from the tailnet domain, peer display name, share name in source). ([Taildrive docs, "How it works"](https://tailscale.com/docs/features/taildrive#how-it-works); [`Remotes` names](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive.go#L346-L365); [MagicDNS naming](https://tailscale.com/docs/features/magicdns))
- **FACT:** No public sharing, no sync/versioning/conflict resolution, and no quota are described in the Taildrive docs. Absence in docs is not proof none exists, but **COULD NOT VERIFY** any such feature. Shown instead: in-place WebDAV access to an existing folder. ([Taildrive docs](https://tailscale.com/docs/features/taildrive))

### 5.2 File and share names

- **FACT — share names:** share names are lowercased and trimmed; docs and CLI help say only lowercase letters `a-z`, underscore `_`, parentheses `()`, or spaces are allowed. **Source discrepancy:** `validShareName` also allows digits `0-9`, which docs/help omit. Leading/trailing spaces are stripped. ([Taildrive docs, Windows](https://tailscale.com/docs/features/taildrive#windows); [local `tailscale drive --help`]; [`NormalizeShareName`/`validShareName`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote.go#L113-L145))
- **FACT — file names inside a share:** Taildrive serves the underlying host directory through WebDAV; per-file naming constraints are therefore the host filesystem's plus the WebDAV client's, not a Taildrive filename allow-list (docs describe no per-file rules). **COULD NOT VERIFY** any Taildrive-specific per-file rule beyond WebDAV/OS behavior. ([`FileServer` `webdav.Dir(path)`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/fileserver.go#L103-L108))
- **FACT — Unicode normalization fix:** `normalizingFS` resolves canonically equivalent (NFC/NFD) filenames when exact lookup fails; source references issue [#15020](https://github.com/tailscale/tailscale/issues/15020) (Unicode filenames; closed 2026-07-27). This is a recent fix; older clients may still fail on composed/decomposed names. ([`normalizingFS`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/normfs.go#L18-L83); [issue #15020](https://github.com/tailscale/tailscale/issues/15020))
- **FACT — open platform name/listing bug reports (anecdotal, not documented limits):** iOS cannot create a directory inside a share ([#14499](https://github.com/tailscale/tailscale/issues/14499)); macOS editing files stops working after a few seconds ([#17508](https://github.com/tailscale/tailscale/issues/17508)); apps freeze saving `.docx`/PDF to a Taildrive folder on macOS ([#17101](https://github.com/tailscale/tailscale/issues/17101)); listing fails on a directory containing a FIFO ([#13631](https://github.com/tailscale/tailscale/issues/13631)); listing "mostly broken on macOS" ([#14319](https://github.com/tailscale/tailscale/issues/14319)); Windows share issues ([#13912](https://github.com/tailscale/tailscale/issues/13912)). Spaces in directory names was reported and closed ([#13632](https://github.com/tailscale/tailscale/issues/13632)).
- **Assessment:** for a consumer v1, test filenames with spaces, non-ASCII/Unicode (NFC/NFD), very long paths, FIFOs/symlinks, Office temp-file save patterns, and iOS directory creation before promising file management.

### 5.3 Performance

- **COULD NOT VERIFY** any published Taildrive throughput, latency, connection-count, or per-file-size limit for Taildrive itself. The Taildrive docs list no numeric performance limits; the only documented file-size limit is the **Windows WebClient 50 MB default** (registry max 4 GB) on the Windows mount path. ([Taildrive docs, Limitations / Windows](https://tailscale.com/docs/features/taildrive#limitations); [Taildrive docs, Windows](https://tailscale.com/docs/features/taildrive#windows))
- **FACT (source design detail):** the local WebDAV proxy caches file metadata for `statCacheTTL = 10s` "to avoid excessive network roundtrips", analogized in a comment to Windows SMB's `DirectoryCacheLifetime`. ([`statCacheTTL`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/local_impl.go#L20-L32))
- **FACT:** no rate limiting/throttling or max request/file size was found in the Taildrive file-server path inspected; each share uses the in-memory `webdav.NewMemLS()` lock system and Go's `http.Serve`. ([`FileServer.AddShareLocked`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/fileserver.go#L101-L108); [`FileServer.Serve`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/fileserver.go#L80-L83))
- **FACT:** open issue reports describe freezes/slow saving on macOS with Office/Chrome and Linux→macOS editing failures ([#17101](https://github.com/tailscale/tailscale/issues/17101), [#17508](https://github.com/tailscale/tailscale/issues/17508)); another report says Taildrive saving stalls only via the WebDAV mount and works via the machine's Tailscale IP (comment on #17101). These are single-user reports; no benchmark was found.
- **Assessment:** assume Taildrive performance is "adequate for document browsing, unproven for large media or many small files"; if performance is a product requirement, benchmark on the target OS clients (Finder/Explorer/Files are known to do chatty WebDAV metadata operations) before committing v1.

### 5.4 Other alpha/security cautions

- **FACT:** initial client support is 1.64.0+; older clients cannot access. `rclone` on ≤1.64.2 fails without `--inplace`; docs recommend 1.65.75+ (unstable channel note). ([Taildrive docs, Limitations](https://tailscale.com/docs/features/taildrive#limitations))
- **FACT:** LocalAPI share-management endpoints currently lack `PermitWrite` checks (open issue [#21492](https://github.com/tailscale/tailscale/issues/21492)); the CLI shows a misleading sudo/operator hint for the policy-disabled 403 (open [#22502](https://github.com/tailscale/tailscale/issues/22502)). Treat both as alpha rough edges.
- **FACT:** HTTPS for Taildrive is an open feature request ([#16479](https://github.com/tailscale/tailscale/issues/16479)); do not expect TLS on `100.100.100.100:8080`.

---

## 6. Fallback if Taildrive cannot carry v1

If the policy-gated, HTTP-only, alpha, desktop-host-only model is too restrictive for "any Tailscale user, five platforms, simple", TailCloud should own the tailnet file service itself and use Taildrive only as an optional interop/mount layer.

**Fallback shape (analysis using already-verified Tailscale primitives from the companion research file):**

1. **App-owned HTTP file service on the host**, bound to loopback or a tailnet interface, exposed tailnet-only through **Tailscale Serve** (HTTPS reverse proxy with tailnet ACLs and identity headers). Serve gives a clean HTTPS URL on the node's MagicDNS name, supports path mounts, and can inject `Tailscale-User-*` / app-capability headers for authorizing peers. ([transport facts §2, §4](tailscale-transport-facts.md); [Serve docs](https://tailscale.com/docs/features/tailscale-serve); [Serve identity headers](https://tailscale.com/docs/features/tailscale-serve#identity-headers))
2. **App-level sharing and per-user/per-share authorization** in TailCloud, so adding a share does not require a tailnet-policy edit; Tailscale identity (`whois`/Serve headers/app caps) is the login, but TailCloud owns share ACLs, tokens, expiry and revocation.
3. **Public links outside the tailnet** remain TailCloud's separate sharing surface via **Funnel** (remember the reference-host port constraint: Serve already occupies 443/8443, so Funnel needs explicit `--https=10000`) or an app-owned relay; Taildrive cannot do public sharing. ([transport facts §1, reference-host cautions](tailscale-transport-facts.md); [Funnel docs](https://tailscale.com/docs/features/tailscale-funnel))
4. **Optional Taildrive adapter:** if present, use Taildrive only to expose a chosen folder to OS-native mounts (Finder/Explorer/Files/davfs2), still gated by policy; the app's own client path stays independent of policy edits and WebDAV quirks.
5. **Alternative transports** already researched: direct app listener on the node's Tailscale IP + `tailscale whois`, or `tsnet` embedding its own node. Both trade away the "use the existing Tailscale client/identity" simplicity differently; see [transport facts §5, §6](tailscale-transport-facts.md). SMB is not a good cross-platform answer (mobile support uneven, Windows-centric, and still needs policy/port handling); the idea's constraint already rejects exposing SMB to the internet.

**What Taildrive realistically carries vs. what it cannot:**

| Requirement | Taildrive reality |
|---|---|
| Desktop host shares a folder in place | Yes (Linux/macOS/Windows), alpha; Linux TBD on sudo/su; Windows needs GUI process; macOS sandboxed bookmark caveat |
| Mobile host shares | **No** (iOS/Android access only) |
| Tailnet devices browse/read/write | Yes, if policy has `drive:share` + `drive:access` + grants; ro/rw per share name |
| Zero-config for any Tailscale user | **No**: policy edit by Owner/Admin/Network admin; no LocalAPI/CLI policy path |
| Per-file/per-folder dynamic sharing from the app | **No** in Taildrive itself: grants are static policy names; whole shares only; no per-file ACLs |
| In-app cross-platform UI | Native WebDAV client feasible; in-app browser **not** viable (CORS, mixed content, no PROPFIND support) |
| HTTPS clients / browser-friendly | **No** (HTTP only at Quad100:8080; some Android clients reject it; ATS/cleartext exceptions needed in own app) |
| Shared-in devices / cross-tailnet recipients | **No** |
| Public share links | **No** (separate Funnel/relay path required) |
| Performance guarantees | Not documented; benchmark needed |

**Assessment:** Taildrive is a reasonable **optional** "mount this folder as a network drive on your tailnet desktops" feature and can be the transport for a desktop-hosted, pre-configured tailnet file browser, but it is not sufficient as the foundation for a five-platform zero-config consumer v1. The policy dependency, mobile-host exclusion, coarse static grants and browser/HTTPS constraints are product-level blockers; a TailCloud-owned service behind Serve is the safer core.

---

## Live verification on this host (2026-12-28, read-only)

- `/usr/sbin/tailscale version` → `1.104.7` (commit `fb3b9b2964ace04490fbd65d4f26a0eaf362131f-dirty`).
- `/usr/sbin/tailscale drive --help` lists `share`, `rename`, `unshare`, `list`, each marked `[ALPHA]`; describes `drive:share` / `drive:access` node attributes, `/<tailnet>/<machine>/<share>`, `100.100.100.100:8080`, and share-name rules (lowercase a-z, `_`, `()`, spaces; leading/trailing spaces omitted). The local help does **not** mention digits.
- `/usr/sbin/tailscale status --json` (read-only) shows a user-owned node with capabilities including `funnel`, `https`, `https://tailscale.com/cap/file-sharing`, `https://tailscale.com/cap/is-admin`, `https://tailscale.com/cap/is-owner`; **neither `drive:share` nor `drive:access`** is present, and `CapMap` has no drive capability entry.
- `/usr/sbin/tailscale drive list` as the non-root user → `Access denied: taildrive sharing not enabled, please add the attribute "drive:share" to this node in your ACLs' "nodeAttrs" section` plus the CLI's `sudo tailscale drive list` / `--operator` hint. This is the known misleading-hint behavior in issue [#22502](https://github.com/tailscale/tailscale/issues/22502); the policy reason is the node's missing `drive:share`.
- `/run/tailscale/tailscaled.sock` and `/var/run/tailscale/tailscaled.sock` are mode `0666` (consistent with issue [#21492](https://github.com/tailscale/tailscale/issues/21492)); no policy, Serve/Funnel, host setting or service was changed.
- **NOT CHECKED (would require changing policy or running other OSes):** actual share creation/access on this tailnet, macOS Finder/GUI behavior, Windows WebClient behavior, iOS/Android client behavior, performance benchmarks.

---

## Sources

### Official Tailscale documentation

- [Taildrive](https://tailscale.com/docs/features/taildrive) (markdown copy fetched 2026-12-28; page says last validated Jan 5, 2026)
- [Tailscale CLI reference](https://tailscale.com/docs/reference/tailscale-cli) (drive, status, set)
- [Quad100 / 100.100.100.100](https://tailscale.com/docs/reference/quad100)
- [Edit access control policies in your tailnet policy file](https://tailscale.com/docs/features/tailnet-policy-file/manage-tailnet-policies)
- [User roles](https://tailscale.com/docs/reference/user-roles)
- [Grants](https://tailscale.com/docs/features/access-control/grants)
- [Tailnet policy file syntax](https://tailscale.com/docs/reference/syntax/policy-file)
- [Trust credentials](https://tailscale.com/docs/reference/trust-credentials)
- [Tailscale API](https://tailscale.com/docs/reference/tailscale-api)
- [Tailscale identity](https://tailscale.com/docs/concepts/tailscale-identity)
- [MagicDNS](https://tailscale.com/docs/features/magicdns)
- [Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve) and [Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel) (fallback references; details in companion research file)
- [Tailscale public API doc snapshot, v1.68.0 — Update policy file](https://github.com/tailscale/tailscale/blob/v1.68.0/publicapi/tailnet.md#update-policy-file) (the current API docs moved to `tailscale.com/api-docs`; this snapshot documents the whole-file replacement/`If-Match` behavior)

### Tailscale source at `b3c6c81757947c70eb17104a2c5403dfbf3580a5`

- [CLI drive subcommands — `cmd/tailscale/cli/drive.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/drive.go#L19-L65)
- [LocalAPI drive endpoints — `ipn/localapi/localapi_drive.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi_drive.go#L20-L140)
- [LocalAPI handler permissions/config — `ipn/ipnserver/server.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L210-L223)
- [LocalAPI origin/Host checks — `ipn/localapi/localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L247-L330)
- [LocalAPI read/write classification — `ipn/ipnauth/ipnauth.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnauth/ipnauth.go#L166-L210)
- [LocalAPI client methods + stability warning — `client/local/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/local.go#L1577-L1645)
- [Share names, permissions, share struct — `drive/remote.go` / `drive/remote_permissions.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote.go#L113-L145)
- [Node attributes — `tailcfg/nodecap/nodecap.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/nodecap/nodecap.go#L185-L190); [peer caps — `tailcfg/peercap/peercap.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/peercap/peercap.go#L44-L50)
- [Drive state/prefs, remotes discovery, transport — `ipn/ipnlocal/drive.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive.go#L340-L397); [`DriveSharingEnabled`/`DriveAccessEnabled`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/drive_tomove.go#L18-L30); [`ipn/prefs.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/prefs.go#L321-L323)
- [Quad100 interception / drive connection — `ipn/ipnlocal/netstack.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/netstack.go#L21-L36); [`handleDriveConn`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/local.go#L6261-L6268)
- [PeerAPI drive handler — `ipn/ipnlocal/peerapi_drive.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/peerapi_drive.go#L26-L90); [PeerAPI Origin/Referer rejection — `ipn/ipnlocal/peerapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/peerapi.go#L328-L336)
- [Per-user file server / permissions / sudo-su — `drive/driveimpl/remote_impl.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/remote_impl.go#L69-L114) and [lines 201-237](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/remote_impl.go#L201-L237), [lines 324-365](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/remote_impl.go#L324-L365), [lines 410-420](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/remote_impl.go#L410-L420)
- [Sandboxed vs non-sandboxed share-as behavior — `drive/remote_unix.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote_unix.go#L8-L16) and [`drive/remote_nonunix.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/remote_nonunix.go#L7-L13)
- [Local WebDAV filesystem, stat cache — `drive/driveimpl/local_impl.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/local_impl.go#L20-L32)
- [File server handler — `drive/driveimpl/fileserver.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/fileserver.go#L101-L162)
- [Unicode normalization — `drive/driveimpl/normfs.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/drive/driveimpl/normfs.go#L18-L83)
- [Vendored WebDAV handler — `tailscale/xnet` `webdav/webdav.go`](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L43-L71) ([OPTIONS handler](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L173-L193), [GET on directory](https://github.com/tailscale/xnet/blob/8497ac4dab2ebe74951b8e0e2780eee4fe8b1c9a/webdav/webdav.go#L195-L214))
- [`go.mod` pin for `tailscale/xnet`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/go.mod#L128)

### Tailscale GitHub issues (first-party reports, not guarantees)

- [#21492 — Taildrive share and file-server endpoints not gated on PermitWrite](https://github.com/tailscale/tailscale/issues/21492) (open)
- [#22502 — sudo/--operator hint shown for non-permission 403s](https://github.com/tailscale/tailscale/issues/22502) (open)
- [#16479 — Allow accessing Taildrive over HTTPS](https://github.com/tailscale/tailscale/issues/16479) (open)
- [#20975 — Android INCLUDE split tunneling breaks Taildrive (502)](https://github.com/tailscale/tailscale/issues/20975) (open)
- [#14499 — iOS unable to create a new directory inside Taildrive share](https://github.com/tailscale/tailscale/issues/14499) (open)
- [#22008 — Files app Tailscale location stuck on Authentication Required](https://github.com/tailscale/tailscale/issues/22008) (open)
- [#17101 — Apps freeze saving .docx/PDF to Taildrive folder](https://github.com/tailscale/tailscale/issues/17101) (open)
- [#17508 — Linux share, macOS client, editing files only works for a few seconds](https://github.com/tailscale/tailscale/issues/17508) (open)
- [#15020 — Unicode characters in Taildrive filenames causing errors](https://github.com/tailscale/tailscale/issues/15020) (closed completed 2026-07-27)
- [#13632 — Spaces in dir names causes file "not found" errors](https://github.com/tailscale/tailscale/issues/13632) (closed completed 2025-09-03)
- [#13631 — Fails to list dir contents with fifo file](https://github.com/tailscale/tailscale/issues/13631) (open)
- [#15778 — Taildrive does not list own machine's shares](https://github.com/tailscale/tailscale/issues/15778) (open)
- [#14319 — Taildrive listing mostly broken on macOS](https://github.com/tailscale/tailscale/issues/14319) (open)
- [#13912 — Taildrive shares seem borked on Windows](https://github.com/tailscale/tailscale/issues/13912) (open)
- [#16093 — Taildrive requires su](https://github.com/tailscale/tailscale/issues/16093) (open)
- [#22413 — OpenWrt: Taildrive won't work until sudo package installed](https://github.com/tailscale/tailscale/issues/22413) (closed)
- [#13488 — Accessing some Taildrive directories in iOS Files loops back to root](https://github.com/tailscale/tailscale/issues/13488) (open)

### Platform and standards sources

- [Microsoft Learn: Using the WebDAV Redirector](https://learn.microsoft.com/en-us/iis/publish/using-webdav/using-the-webdav-redirector) (`FileSizeLimitInBytes` default 50,000,000 bytes, WebClient service)
- [Apple: NSAppTransportSecurity](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity)
- [Apple: NSExceptionDomains](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity/nsexceptiondomains)
- [Apple: NSAllowsLocalNetworking](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity/nsallowslocalnetworking)
- [Android: Network security configuration](https://developer.android.com/privacy-and-security/security-config)
- [Android 17 behavior changes (cleartext deprecation)](https://developer.android.com/about/versions/17/behavior-changes-all)
- [WHATWG Fetch Standard — CORS protocol](https://fetch.spec.whatwg.org/#cors-protocol)
- [W3C Mixed Content](https://w3c.github.io/webappsec-mixed-content/)
- [W3C Secure Contexts — Is origin potentially trustworthy?](https://w3c.github.io/webappsec-secure-contexts/#is-origin-trustworthy)

### Local CLI commands used (read-only)

- `/usr/sbin/tailscale version`
- `/usr/sbin/tailscale drive --help`
- `/usr/sbin/tailscale drive list`
- `/usr/sbin/tailscale status --json`
- `ls -l /run/tailscale/tailscaled.sock`
