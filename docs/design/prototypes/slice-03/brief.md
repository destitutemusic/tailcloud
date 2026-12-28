# Slice 03 — Public Share Links design brief

**For:** `dev-build` implementing GitHub #23–#27 (#23 Download Links end to end first).
**Companion prototype:** `prototype.html` (single file, open in a browser; grouped screen selector at the top, `#<screen-id>` deep links).
**Grounded in:** `docs/spec.md` (Implementation, Testing, Further Notes), ADR 0003 & 0005, ADR 0002, `docs/design/v1-user-flows.md` §3/§5/§6, `GLOSSARY.md`, issues #23–#27. Format and visual language match `docs/design/prototypes/slice-02/`.

Glossary terms are used literally in all copy: **Tailnet**, **Device**, **Host**, **Host Owner**, **Client**, **Shared Folder**, **Share Link**, **Download Link**, **Drop Link**, **Recipient**, **Link Request**. Avoid *server*, *node*, *peer*, *machine*, *cloud*, or *share* as a noun for a Shared Folder in user-facing text.

**Ticket boundary:** #23 (Download Links end to end), Funnel guided approval, Links tab list + revoke, and #23 Recipient pages are specified as buildable. #24 (password protection), #25 (Drop Links), #26 (link management, logs, alerts, folder link-request settings) and #27 (Client Link Requests) are shown as clearly marked later-ticket screens/fixtures so those tickets do not invent UX later.

---

## 1. Visual direction and layout

**Direction — "instrument panel" (inherited from Slice 02):** warm paper fields, ink hairlines, a single signal-orange action colour, monospace for paths, URLs, sizes and commands. No gradients, no illustration, no decorative charts.

| Token | Value | Use |
|---|---|---|
| `--paper` | `#F4F1EA` | App and Recipient page background |
| `--surface` | `#FBF9F4` | Cards, tables, dialogs |
| `--ink` | `#16211F` | Text, primary borders |
| `--muted` | `#5C6763` | Secondary text |
| `--line` | `#D9D4C7` | Hairline rules (1px) |
| `--signal` | `#D9532F` | Primary action, active tab |
| `--ok` | `#2E6B5E` | Active / connected |
| `--warn` | `#B4691E` | Waiting / degraded |
| `--danger` | `#B53A2B` | Destructive confirmation, unavailable |

### 1.1 Desktop host UI (React + TypeScript + Vite + Tailwind)

- Same 980 × 620 min window, 216px left rail, 56px header, 24px content padding, 8px grid as Slice 02. The **Links** tab sits beside **Contents** in the Shared Folder view (replacing the Slice 02 `#host-folder-links` placeholder).
- **Share sheet:** 460px centred dialog over a 40% `--ink` scrim; 1px `--ink` border, 3px `--signal` left rule, 20px padding, Esc cancels. Fields stacked on an 8px grid; labels 13px semibold, helper text 12px `--muted`; radio group for expiry; warning callout with `--warn` left rule.
- **Created state:** 460px dialog or panel with a single readonly mono URL field (`height:36px`, `--surface`, 1px `--line`), **[Copy link]** primary and **[Done]** ghost; copied confirmation replaces button label with `Copied` for ~1.2 s.
- **Links tab:** 44px table rows with columns Link (label + target), Permission, Expiry, Status, Actions (Copy, Revoke, and later-ticket `Edit` / `Log` disabled with `#26` hint). `--ok` Active badge, `--muted` Expired, `--danger` Revoked.
- **Confirmation dialog:** 420px, 3px `--danger` left rule, Cancel default focus; no stacked dialogs.
- **Buttons:** height 36px, 4px radius, 12px×16px padding; primary `--signal`, outline `--ink`, destructive `--danger`, ghost text; 2px `--ink` focus ring.
- **Loading:** one understated mono status line, shown only while the real operation is in flight.

### 1.2 Recipient web pages (server-rendered HTML)

- Minimal standalone page: `--paper` background, max-width 560px centred column, 56px top rule with TailCloud wordmark only — no app rail, no navigation, no account or Tailscale UI.
- **CSP is `self` only (ADR 0005), so Recipient pages ship inline CSS and a system font stack** (`system-ui, sans-serif` + `ui-monospace, monospace`), not Google Fonts or external assets. Response headers: `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`, HSTS set by the link server.
- No cookies except the #24 1-hour HttpOnly password-session cookie scoped to `/s/<token>`; no tracking cookies, no user-agent storage.
- Primary action `--signal`, 36px height, 4px radius; mono for file names, sizes and `.zip` note.

---

## 2. Share sheet — Host creates a Download Link (#23)

Entry: Shared Folder **Contents** → select a file or folder → **Share** (prototype `#contents-share-menu`).

> **Share <file or folder name>**
> Choose what people outside your Tailnet can do with this item.
> **Download Link** — `Recipients can download this file or folder.` **[Download Link]** (enabled, #23)
> **Drop Link** — `Recipients can upload files into a folder without seeing its contents.` **[Drop Link]** (marked `LATER · #25`, disabled)
> **Request a link** — `Available to Clients when the Host Owner enables Link Requests.` (marked `LATER · #27`, disabled)

### 2.1 Download Link form (`#share-sheet`)
> **Create a Download Link** · `Target: <file-or-folder name> · <Shared Folder name>`
> **Label** (optional) — placeholder `e.g. Q3 report for Alex`
> **Expires** — radio group: `1 day` / **`7 days` (default)** / `30 days` / `Never`
> Online-only warning (`--warn` rule): `This link only works while this Host is online. If TailCloud or this computer goes offline, recipients see an error — files are not queued or relayed.`
> **[Cancel]** **[Create link]**

No password field in #23 (see contract gap §7). No quotas, count limits or per-link size caps; the only ceiling is free disk on the Host.

### 2.2 Loading and errors
- Creating: `Creating Share Link…` (`#share-loading`).
- Creation failure: `Couldn't create the Share Link` / `Check that Tailscale Funnel is enabled and a Funnel port is available, then try again.` **[Try again]** **[Cancel]** (`#share-error`).
- Host offline while creating: banner `This Host is offline. A Share Link won't work until TailCloud and Tailscale are running.` **[Recheck]** (`#host-offline-warn`).
- Tailscale off: banner `Tailscale is off. Start Tailscale to reach your Tailnet and create Share Links.` **[Recheck]** (`#ts-off-banner`).

### 2.3 Created state (`#share-created`)
> **Share Link created**
> `<https://omarchy.destitutemusic.ts.net:10000/s/k7Qp2vRm9Xw4pL2q>` (readonly mono; `:10000` appears only when the chosen Funnel port isn't 443)
> **[Copy link]** **[Done]**
> Copied confirmation: `Copied to clipboard`
> `This link only works while this Host is online. It is active until it expires or you revoke it.`

Token is 128-bit URL-safe random and lives only in the path. The same URL is used for unknown, expired and revoked tokens' single unavailable page.

### 2.4 Drop Link form (`#share-sheet-drop`, later #25)
Same layout and the same online-only warning; heading **Create a Drop Link**, helper `Recipients can upload files into <folder name>. They cannot see what is already in the folder. Uploads are untrusted — no antivirus scanning in v1.` Badge `LATER · #25`.

---

## 3. Funnel guided approval step (#23)

Shown when Funnel approval is needed; skippable with **Maybe later** so a Host can still browse and manage local folders. Live command is **only** the explicit chosen-port form:

> **Enable public links once** · `Chosen Funnel port: 10000` (app supplies `<chosen-port>` and `<link-port>`)
> `1. Run tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port> in a terminal and approve the prompt.` **[Copy command]**
> `TailCloud supplies the chosen free Funnel port and the loopback link server port. Existing 443/8443 Serve-private handlers stay private; no reset command is ever run.`
> **[Recheck]** · **Maybe later**
> Checking: `Checking Funnel access…` · Failure: `Funnel isn't enabled for this Tailnet yet.`

### 3.1 All Funnel ports taken (`#funnel-ports-taken`)
> **Public Share Links are unavailable**
> `Ports 443, 8443 and 10000 are in use by other services. Free one and recheck.`
> `TailCloud never touches Serve-private handlers or another app's Funnel mount, and never runs a reset command.`
> **[Recheck]** · **[Maybe later]**

Port order: 443 → 8443 → 10000, picking the first free or already-TailCloud-owned port; skipped ports stay untouched. The mount exists only while at least one **active** link (not revoked, not expired) exists; it is removed with the last active link and re-asserted at startup.

---

## 4. Links tab — Host Download Links list + revoke (#23)

Reached from Shared Folder view → **Links** tab. Empty state (`#links-empty`):

> **No Share Links yet**
> `Share a file or folder from the Contents tab to send it to someone outside your Tailnet.`
> **Online-only note:** `Share Links only work while this Host is online.`
> Later-ticket features reserved here (`LATER · #26`): edit label/expiry/password, activity log, desktop alerts, per-folder Link Request settings; `LATER · #27`: Client Link Requests and My requests.

### 4.1 Populated list (`#links-list`)
The **Links** tab badge shows the count of **active** links (not revoked and not expired).
Columns: **Link** (label + target file/folder), **Permission**, **Expiry**, **Status**, **Actions**.
- Sample `#23` rows: `Q3 report for Alex` (target `Q3 report.pdf`, Download, `Expires in 6 days`, `Active`), `Team handoff` (target `Inbox/`, Download, `Never`, `Active`), `Old handoff` (target `archive.zip`, Download, `Expired`, `Expired`), `Revoked sample` (target `notes.md`, Download, `Expired 2 days ago`, `Revoked`).
- Actions per row: **[Copy]** (copies the link URL; `Copied` confirmation), **[Revoke]** (destructive; `#26` Edit / Log shown disabled with `LATER · #26` hint).
- Status definitions: **Active** = not revoked and not expired; **Expired** = past expiry; **Revoked** = permanently revoked. Expired-but-unrevoked links do not keep the Funnel mount.
- Footer note: `Share Links only work while this Host is online. Revocation is permanent; the same "This link is no longer available." page is shown for revoked, expired and unknown links.`

### 4.2 Revoke confirmation (`#revoke-confirm`)
> **Revoke this Share Link?**
> `This link stops working immediately and cannot be restored. Anyone opening it will see "This link is no longer available."`
> **[Cancel]** **[Revoke link]** (destructive)
> While working: `Revoking Share Link…` · Failure: `Couldn't revoke the Share Link. Try again.`

### 4.3 Later-ticket detail fixture (`#link-detail-later`, #26/#27)
Panel labelled `LATER · #26 / #27`: edit label/expiry/password, per-link activity log (timestamp, event, file/folder name, size, completed or not, Recipient IP from trusted `X-Forwarded-For`; tailnet Link Requests by `LoginName`), desktop alerts toggle, per-folder Link Request settings (off by default; when enabled: Download only, max expiry 7 days, password not required), and Client **My requests** (active / expired / revoked). None of these controls are #23 functionality.

---

## 5. Recipient web pages (#23 core; #24/#25 later)

Minimal server-rendered HTML, web only, no account and no Tailscale.

### 5.1 Download Link, file (`#recipient-file`)
> **TailCloud**
> **Q3 report.pdf**
> `2.4 MB · Shared with you`
> **[Download]**
> `This link works only while the Host is online.`

### 5.2 Download Link, folder (`#recipient-folder`)
> **TailCloud**
> **Inbox**
> `4 files · Shared with you`
> File list (each row has an individual **Download** link): `Q3 report.pdf · 2.4 MB`, `notes.md · 14 KB`, `photo-01.jpg · 1.8 MB`, `photo-02.jpg · 2.1 MB`
> **[Download all (.zip)]** — `Streams one .zip of the folder.`
> `This link works only while the Host is online.`

No directory listings outside the link's target folder; symlinks pointing outside are refused.

### 5.3 Unavailable (`#recipient-unavailable`)
> **TailCloud**
> **This link is no longer available.**
> No reason, no hint, no login or retry action. The **same page** is used for unknown, expired and revoked tokens (constant-time token lookup, no oracle).

### 5.4 Host offline (`#recipient-offline` — behaviour note, not a designed server page)
When the Host is offline, the Recipient sees a browser/Tailscale error or `502`. Links stay listed on the Host and resume when the Host and app return — **no queueing, no retry, no relay fallback**. Shown in the prototype as a documentation panel so #23 does not invent a fallback UI.

### 5.5 Password prompt (`#recipient-password-later`, later #24)
Badge `LATER · #24`:
> **Enter the password**
> `This link is protected.`
> Password field · **[Continue]**
> Throttled state: `Too many incorrect attempts. Try again in 1 minute.` (5 wrong attempts per link+IP → 1-minute lockout doubling to 15 minutes). Correct password sets a 1-hour HttpOnly session cookie scoped to `/s/<token>`; no password hints; passwords stored only as Argon2id hashes.

### 5.6 Drop Link upload (`#recipient-drop-later`, later #25)
Badge `LATER · #25`:
> **Upload files to Inbox**
> `Choose files to send. You cannot see what is already in this folder.`
> `Uploads are untrusted and are not antivirus-scanned in v1.`
> **[Choose files]** (multiple) · progress rows (`notes.md · 42%` → `notes.md · Uploaded`) **[Done]**
> `Files keep their names; an existing name becomes name (1).ext. Uploads are refused if free disk would drop below 1 GB or 5%, and at most 4 uploads run at once.`

---

## 6. Microcopy index — empty, loading, error, confirmation, result

| State | Surface | Exact copy |
|---|---|---|
| Empty Links tab | Host Links tab | `No Share Links yet` / `Share a file or folder from the Contents tab to send it to someone outside your Tailnet.` |
| Creating link | Share sheet | `Creating Share Link…` |
| Created link | Share sheet result | `Share Link created` / `Copied to clipboard` / `This link only works while this Host is online.` |
| Creation failed | Share sheet | `Couldn't create the Share Link` / `Check that Tailscale Funnel is enabled and a Funnel port is available, then try again.` |
| Host offline on create | Share sheet banner | `This Host is offline. A Share Link won't work until TailCloud and Tailscale are running.` |
| Tailscale off | Host banner | `Tailscale is off. Start Tailscale to reach your Tailnet and create Share Links.` |
| Funnel needs approval | Guided step | `Checking Funnel access…` / `Funnel isn't enabled for this Tailnet yet.` / `Maybe later` |
| Funnel ports taken | Blocking state | `Public Share Links are unavailable` / `Ports 443, 8443 and 10000 are in use by other services. Free one and recheck.` |
| Revoke confirmation | Dialog | `Revoke this Share Link?` / `This link stops working immediately and cannot be restored.` |
| Revoking | Dialog | `Revoking Share Link…` / `Couldn't revoke the Share Link. Try again.` |
| Unknown, expired, revoked | Recipient | `This link is no longer available.` |
| Host offline | Recipient (browser) | Browser/Tailscale error or `502`; no queueing or relay fallback |
| Password lockout (#24) | Recipient | `Too many incorrect attempts. Try again in 1 minute.` |
| Rate limit (#24) | Recipient | `429` at 60 requests/min, burst 30 (per trusted `X-Forwarded-For` IP) |

---

## 7. Contract gaps and open questions

1. **Password field in the #23 share sheet.** Flow §3 lists `optional password` in the single "share a link" step, while #23's acceptance criteria cover Download Links without password UI and #24 owns password protection. Smallest choice consistent with the tickets: #23 ships label + expiry + online-only warning; password is a `#24` later-ticket field. Confirm whether #23 should render a disabled password field for layout or omit it entirely.
2. **Expiry transitions on the Links tab.** Flow §2/−#26 call for live status including expiry transition via injected clock; #23 renders active/expired/revoked rows from live link state without edit/log controls. Confirm that #23's list intentionally omits "last activity" (owned by #26's log).
3. **Recipient "Shared with you" subtitle.** Not specified verbatim in spec/flows; added as a neutral one-line context label with no sender identity or metadata leak. Confirm or replace with a shorter label.
4. **Drop Link untrusted label placement.** ADR 0005 requires Drop uploads labelled untrusted on the Recipient upload page and the Host surface; #23 does not create Drop Links, so the label is specified in the `#25` screen and reserved for #25's Host share sheet.
