# TailCloud v1 — user flows and onboarding

The complete v1 journey for a Host Owner, a Client, and a Recipient. Every step here follows a recorded decision (ADR 0001–0004, glossary in `GLOSSARY.md`, access-control and transport tickets).

## 1. First run — desktop Host

1. **Welcome** — one line on what TailCloud does; **Get started**.
2. **Tailscale check** — if Tailscale is missing or not running: "Tailscale is required", a button opening `tailscale.com/download`, and **Recheck**. TailCloud does not bundle or install Tailscale.
3. **Attach a folder** — native folder picker. The folder becomes a **Shared Folder**; its Taildrive share is created automatically (`tailscale drive share`, sanitised name).
   - Missing `drive:share` / `drive:access` or Tailscale < 1.64 → guided policy step showing this exact snippet (merge into the existing policy, never auto-applied), a button to the admin policy page, **Recheck**:

     ```json
     {
       "nodeAttrs": [
         { "target": ["*"], "attr": ["drive:access"] },
         { "target": ["autogroup:admin"], "attr": ["drive:share", "drive:access"] }
       ],
       "grants": [
         {
           "src": ["autogroup:member"],
           "dst": ["autogroup:self"],
           "app": { "tailscale.com/cap/drive": [{ "shares": ["*"], "access": "rw" }] }
         }
       ]
     }
     ```

     The Host cannot read tailnet grants from its own CapMap; a missing grant appears on the Client as an explicit Taildrive access/denied error with a policy hint, never a silent empty folder list.
   - Funnel not enabled yet → one-time Funnel step showing `tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port>` (always with the chosen Funnel port and loopback target, never without `--https` and never a reset command), **Recheck** verifies 443/8443 Serve-private handlers stay private.
4. **Home** — Shared Folders (with each folder's links), discovered Hosts, **Share a link** action.

Settings defaults: **launch at login on**; closing the window keeps TailCloud in the tray/menu bar; Quit from the tray warns when active links would stop working.

## 2. Host — day to day

- **Shared Folders**: add (attach) or remove a folder; removing runs `tailscale drive unshare`. Each folder shows: the folder content, its **Links** tab, and folder settings.
- **Folder settings (link requests)**: Client link requests on/off (off by default; when enabled, defaults are Download only, maximum expiry 7 days, password not required); which kinds allowed (Download and/or Drop); maximum expiry Clients may choose; whether a password is required.
- **Links tab** (Host Owner only): every Share Link — label, target, permission, expiry, status, last activity — and actions: copy, edit label/expiry/password, view log, revoke. Client link requests land here.
- **Link detail / log**: timestamp, event (creation, password/expiry changes, revocation, download, upload), file/folder name, size, completion and Recipient IP from trusted `X-Forwarded-For`; tailnet Link Request logs attribute callers by Tailscale `LoginName`. Logs persist across revocation/expiry until cleared or the link is deleted. Alerts: desktop notification when a request is granted and on every link use (switchable off).
- **Settings**: launch at login, alerts on/off, auto-update on/off.
- Unavailable states: Tailscale off (banner), Taildrive policy missing or Tailscale too old (guided step), port 47800 in use (clear error, no auto port switch), all Funnel ports taken (explanation; public sharing unavailable), Host offline, Taildrive unreachable (error + Retry, no fallback transport), missing Taildrive grant on a Client (explicit access/denied error with policy hint, never an empty folder list).

## 3. Host — share a link

Shared Folder view → select a file or folder → **Share** → **Download Link** or **Drop Link** → optional label → expiry (default 7 days; 1/7/30 days or never) → optional password → **Create link** → copy. A new link warns it only works while the Host is online. A link is active while it is not revoked and not expired; the Funnel mount exists only while at least one active link exists.

## 4. Client — desktop and mobile

- **Hosts** — discovered automatically: each Host with its name and state (Online, or Offline with last seen). Empty state: "No hosts found" + hint about Tailscale ACLs/firewall. Mobile finds Hosts while the app is open (Host-initiated `/tailcloud/v1/hello` announcements to port 47800; node id pinned from the first hello, confirmation on change).
- **Open a Host** → its Shared Folders → browse (name, size, modified time) over Taildrive. A missing Taildrive grant shows an explicit access/denied error with a policy hint, never an empty folder list.
- **File actions**: download/open (OS default app, no in-app preview or editing), upload (multi-select; mobile also via the OS share sheet), new folder, rename, delete (confirmation dialog, permanent). No move, copy, batch operations or background sync in v1.
- **Share**: Share → **Request a link** → only the options the Host allows for that folder (kind, max expiry, password rule) → send. Allowed → link returned immediately, ready to copy. Not allowed → option disabled with a hint.
- **My requests**: a Client's own links in that folder with status (active / expired / revoked).
- No offline cache: browsing needs the Host reachable.

## 5. Recipient — web only

Minimal page in any browser, no account, no Tailscale.

- Password prompt first when the link has a password (retries throttled).
- **Download Link, file**: name, size, Download.
- **Download Link, folder**: folder name, file list with individual downloads, **Download all** (one `.zip`).
- **Drop Link**: upload page (multiple files, progress, success, untrusted-upload label). A Recipient never sees the folder's contents.
- **Expired or revoked**: "This link is no longer available."

## 6. Flows that need design prototypes

- First-run onboarding checklist (Host, desktop).
- Host Home + Shared Folder view with the Links tab (desktop).
- Share sheet — Host creating a link; Client requesting a link (desktop and mobile).
- Host Settings: per-folder link-request permissions.
- Link detail with activity log.
- Mobile: Hosts list, file browser, share-sheet upload.
- Recipient web pages: download page (file, folder), drop upload page, password prompt — HTML/CSS served by the Host's link server.
- Empty/error states: Tailscale off, policy step, port busy, no hosts found, Host offline, disk nearly full.
