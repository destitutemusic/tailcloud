# TailCloud — idea capture

Raw material from the first conversations, before grilling/spec work. Treat as input, not as ratified requirements.

## The idea (owner's words, condensed)

- A simple self-hosted version of Dropbox / WeTransfer / Google Drive, using Tailscale as the network.
- The user installs Tailscale, installs our app, points it at a drive or folder. That host becomes visible to other devices on the tailnet that have our app installed.
- It should be very simple for the user.
- Any file or folder can be shared outside the tailnet to recipients via a link. Recipients can upload or download via the link.
- Build it as a product: OpenRig factory builds it.

## What the app must do

1. **Storage:** a drive or folder attached to the host becomes part of the system. Attaching = choosing a path.
2. **Read/write access:** tailnet devices running the app can browse and read/write the host's shared folders.
3. **Sharing to the outside:**
   - share a specific file or folder as a link,
   - the recipient needs no Tailscale account and no app,
   - the recipient can download, and optionally upload into a share/drop.
4. **Host visibility:** a host running TailCloud shows up to other TailCloud devices on the tailnet, with no manual IPs, ports or config.

## Constraints and design preferences noted so far

From an earlier advisory conversation — to be ratified or rejected during grilling.

- No router port forwarding; no SMB exposed to the internet.
- Public exposure limited to the sharing surface only; private file access stays tailnet-only.
- Link safety: unguessable tokens, expiry, optional password, usage caps, revocation.
- Uploads land somewhere safe/quarantined rather than straight into the main library.
- Data at rest encrypted where practical; backups that are actually restorable.
- Tailscale features considered:
  - Serve — tailnet-only HTTPS reverse proxy.
  - Funnel — public HTTPS on ports 443, 8443, or 10000 only; a port cannot be Serve and Funnel at the same time.
  - Taildrive — WebDAV network drive over the tailnet, governed by the tailnet policy file; still alpha; devices shared in from another tailnet cannot use it.
- Reference infrastructure: Omarchy laptop as the always-on host (Tailscale Serve already occupies 443 and 8443 there); Windows desktop, Android phone and other laptops on the tailnet.

## Open questions (for the grilling session)

- **Platforms:** which OSes ship first (Windows / macOS / Linux / Android)? GUI app, tray app, CLI, or web UI?
- **Architecture:** what runs where — a daemon per host, a local web UI, how do tailnet peers discover each other?
- **Both-ends requirement:** must every device run the app, or can a browser alone browse the tailnet shares?
- **Sharing engine:** Tailscale Funnel directly, our own relay, or both? How do links work for hosts behind CGNAT?
- **Identity:** single user with many devices, or multiple people? How are tailnet peers authorised to access a share — Tailscale identity, app-level accounts, or both?
- **Storage model:** operate in place on the user's drive, or import into an app-managed store? How do edits made outside TailCloud behave?
- **Stack and packaging** for a truly simple install on each platform.
- **Scope for v1** vs. later (sync, versions, mobile apps, quotas, …).
