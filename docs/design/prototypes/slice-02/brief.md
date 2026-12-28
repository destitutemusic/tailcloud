# Slice 02 — desktop Host & Client UI design brief

**For:** `dev-build` implementing GitHub #19–#22.
**Companion prototype:** `prototype.html` (single file, open in a browser; use the screen selector at the top).
**Grounded in:** `docs/design/v1-user-flows.md` §1–2, §4, §6; `docs/spec.md`; ADRs 0001–0005; `GLOSSARY.md`; issues #19–#22.

Glossary terms are used literally in all copy: **Tailnet**, **Device**, **Host**, **Host Owner**, **Client**, **Shared Folder**, **Share Link**, **Recipient**, **Link Request**. Do not use *server*, *node*, *peer*, *machine*, *cloud*, or *share* as a noun for a Shared Folder in user-facing text.

---

## 1. Visual direction and layout

**Direction — "instrument panel":** a quiet, precise tool for your own machine, not a cloud dashboard. Warm paper fields, ink hairlines, a single signal-orange action colour, and monospace for paths, share names, sizes and policy snippets. No gradients, no illustration, no decorative charts.

| Token | Value | Use |
|---|---|---|
| `--paper` | `#F4F1EA` | App background |
| `--surface` | `#FBF9F4` | Cards, table surface, dialogs |
| `--ink` | `#16211F` | Text, primary borders |
| `--muted` | `#5C6763` | Secondary text |
| `--line` | `#D9D4C7` | Hairline rules (1px) |
| `--signal` | `#D9532F` | Primary action, active step |
| `--ok` | `#2E6B5E` | Online / Shared / connected |
| `--warn` | `#B4691E` | Degraded / waiting |
| `--danger` | `#B53A2B` | Destructive confirmations |

**Typography:** `Archivo` for UI and headings, `IBM Plex Mono` for paths, share names, timestamps, sizes, policy snippets and step labels; `Newsreader` italic for the single Welcome sentence. Sizes: 28px screen title, 20px section/card title, 15px body, 13px table/controls, 12px mono metadata. Avoid Inter/Roboto/system fonts.

**Component notes (React + TypeScript + Vite + Tailwind):**

- **Window:** 980px wide × 620px min height, resizable down to 880px; 12px radius, 1px `--ink` outline, no heavy shadow. Desktop app stays in the tray/menu bar when the window closes.
- **First run:** no side rail; centred 520px column, mono step counter (`STEP 1 OF 4`), 4-segment progress rule. Steps for #19–#20: Welcome → Tailscale check → Attach a folder → (guided policy step as needed) → Home. The Funnel screen is a **Slice 03 (#23)** placeholder in this prototype and must not block #20.
- **Signed-in shell:** 216px fixed left rail + main area. Rail holds wordmark, `Shared folders` and `Devices` sections, a status line (`Tailscale connected` / `Tailscale off`) and the tray hint. Main area has a 56px header (breadcrumb or title + primary action) and 24px content padding on an 8px grid.
- **Cards:** 8px radius, 1px `--line`, `--surface`, 16px padding; one card per Shared Folder or Host.
- **Buttons:** height 36px, 12px×16px padding, 4px radius. Primary `--signal`, secondary 1px `--ink` outline, destructive `--danger`, ghost text-only. 2px `--ink` focus ring at 2px offset. Disabled state uses `--line` and `--muted`, never a tooltip-only explanation.
- **Banners:** full width directly under the header; 3px semantic left rule, 12px×16px padding, icon + one-line message + action, `--surface` background.
- **Dialogs:** 420px wide, centred over a 40% `--ink` scrim, 1px `--ink` border, 8px radius, 20px padding. Esc cancels; destructive dialogs put focus on **Cancel** by default. No stacked dialogs.
- **Tables:** 44px row height, `--line` bottom rule, subtle `--paper` hover; Name left, Size and Modified right-aligned in mono, `⋯` action menu at right.
- **Loading:** one understated mono status line (`Checking Tailscale…`, `Loading folder…`) or skeleton rows; no artificial delay, shown only while a real operation is in flight.

---

## 2. First run — desktop Host

### 2.1 Welcome (#19)
> **TAILCLOUD · FIRST RUN** · STEP 1 OF 4
> *Your folders, on your other devices.*
> TailCloud shares folders on this computer with your Tailnet, and lets you send files to people outside it with a link.
> **[Get started]**
> `Requires Tailscale. No accounts, no telemetry, nothing uploaded to us.`

Single action, no sign-in, no terms screen.

### 2.2 Tailscale missing or off (#20)
> **Tailscale is required**
> TailCloud uses your Tailnet to reach your other devices. Install Tailscale and sign in, then check again.
> If Tailscale is installed but stopped: `Tailscale isn't running. Start Tailscale, then check again.`
> **[Open tailscale.com/download]** (`https://tailscale.com/download`, external) · **[Recheck]**

TailCloud never bundles or installs Tailscale. Recheck shows `Checking Tailscale…`; if still missing, inline error `Tailscale is still not available.`

### 2.3 Attach a folder (#20)
> **Attach a folder** · STEP 3 OF 4
> Choose a folder on this computer. It becomes a Shared Folder on your Tailnet — its files stay where they are.
> **[Choose folder…]** · **Not now**
> Under the picker: `Opens your system's folder picker. TailCloud creates the Taildrive share automatically; you never type a command.`
> `Share names use lowercase letters, _, spaces and (). Other characters become _.`

`Not now` goes to Home's empty state; **Attach a folder** remains available there. While sharing: `Creating the Taildrive share for <folder>…`. On failure: `Couldn't share that folder. Check Taildrive policy and try again.`

### 2.4 Guided policy step (#20)
Shown instead of 2.3 succeeding when `drive:share` / `drive:access` are absent from the node CapMap or Tailscale < 1.64. Exact **#8 live-probe shape, member-only**:

> **One Tailnet policy change is needed**
> This Host needs Taildrive sharing and access attributes, and your Tailnet needs a grant. Only a Tailnet Owner or Admin can apply this. Merge these entries into the existing `nodeAttrs` and `grants` arrays in your tailnet policy file:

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

> **[Copy snippet]** · **[Open admin policy page]** (`https://login.tailscale.com/admin/acls/file`, external) · **[Recheck]**
> Status: `Waiting for Taildrive attributes on this device…`
> If Tailscale < 1.64: first line becomes `Tailscale 1.64 or newer is required (found <version>). Update Tailscale, then recheck.`
> Failed recheck: `Taildrive policy attributes aren't active yet. Save the policy and recheck.`

The entries are merged into the existing policy arrays and are never applied by the app; TailCloud never edits the policy file itself. **[Copy snippet]** copies the exact JSON above.

### 2.5 One-time Funnel step — Slice 03 (#23)
**Reserved for issue #23; skippable in #20 so attaching a folder never blocks on Funnel.** Screen badge reads `SLICE 03 · #23`.

> **Enable public links once**
> Share Links need Tailscale Funnel on this Host. Approve Funnel in your Tailnet once; TailCloud supplies the chosen free Funnel port and the loopback link server port, and keeps public access off until you create a Share Link.
> `1. Run tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port> in a terminal and approve the prompt.` **[Copy command]**
> **[Recheck]** · **Maybe later**

TailCloud always passes the explicit chosen Funnel port and loopback link server port. It never invokes Funnel with omitted ports and never runs any `reset` command. **[Copy command]** copies the explicit chosen-port command. Recheck: `Checking Funnel access…`; failure: `Funnel isn't enabled for this Tailnet yet.` `Maybe later` reaches Home with public sharing unavailable and no active links.

---

## 3. Host — Home and Shared Folders (#20)

### 3.1 Home — empty
Header `Home`, primary action **[Attach a folder]**.
- **Shared folders:** `No Shared Folders yet` / `Attach a folder to make it available to your Devices on this Tailnet.` / **[Attach a folder]**
- **Other hosts:** `No other TailCloud Devices found` / `TailCloud finds Hosts automatically on your Tailnet. If none appear, check Tailscale ACLs or a firewall blocking port 47800.`

### 3.2 Home — Shared Folders list
Each card:
- Folder name (20px) + `Shared` badge (`--ok`)
- Local path in mono, truncated with ellipsis; Taildrive share name in mono below (`Taildrive: documents`)
- **Links area:** Slice 02 renders the reserved area and its empty state (`No Share Links yet`) only; no link creation, editing, revocation or log controls ship in #20/#22. Active-link rows shown in the prototype (`<label> · Download · Expires in 6 days`, `<label> · Drop · Never`) are explicitly labelled **Slice 03 fixtures** to reserve row layout — they are not Slice 02 functionality.
- Actions: **[Open]** (browse locally), **[Links]** (opens the Links tab placeholder), **[Remove]** (destructive dialog)

### 3.3 Host Shared Folder view
Header: `← Home` / `<folder name>` / mono local path; tabs **Contents** (active) | **Links** (badge `SLICE 03`).
- **Contents:** table Name / Size / Modified, read from the local filesystem. Note above table: `Shared directly from this computer. Changes here happen on disk.`
- Empty folder: `This folder is empty` / `Add files on this computer, or upload them from a Client on your Tailnet.`
- Loading: `Reading folder…`
- **Links tab placeholder:** `Share Links for this Shared Folder` / `Download Links, Drop Links, Client Link Requests and the activity log are added in Slice 03.` / `Client link requests are off by default for every new Shared Folder.`

### 3.4 Host Settings
> **Settings**
> - **Launch at login** — on by default. `Keeps this Host reachable after you sign in.`
> - **Desktop alerts** — on by default. `Alerts when a Share Link is used or a Link Request is granted.`
> - **Tray behaviour** — `Closing the window keeps TailCloud running in the tray/menu bar. Quit from the tray stops this Host.`
> Footer: `No accounts. No telemetry. Your files stay on this computer.` · **[Quit TailCloud]**

### 3.5 Dialogs
**Remove Shared Folder**
> **Remove <folder name>?**
> This stops sharing the folder with your Tailnet and removes its Taildrive share. Files on this computer are not deleted. Active Share Links for this folder stop working.
> **[Cancel]** **[Remove folder]** (destructive)
> While working: `Removing Taildrive share…`; on failure: `Couldn't remove the Taildrive share. Your folder is still shared.`

**Quit with active links** (shown only when `n > 0`; the `2` in the prototype is a Slice 03 fixture for layout only)
> **Quit TailCloud while <n> Share Links are active?**
> Quitting takes these links offline immediately. Recipients see an error until you reopen TailCloud.
> **[Keep running in tray]** (primary) **[Quit anyway]** (destructive)

---

## 4. Client — desktop flow (#21–#22)

Host and Client share one desktop app, one window and one rail (confirmed decision §6.1). Per flow §1 step 4, **Home** contains both `Shared folders` and `Other hosts`; a Device with Shared Folders attached shows Shared Folders first plus Other hosts, a Device with none shows Devices first. Both surfaces stay reachable because one Device can be both Host and Client.

### 4.1 Devices / Hosts list
Header `Devices`, **[Refresh]**. Each discovered Host:
- Online: `<Host display name>` + `Online` badge + `<n> Shared Folders` + `Open` (whole row clickable)
- Offline: `<Host display name>` + `Offline · last seen <time>` (dimmed; opening shows the unavailable state)

Loading: `Looking for Hosts on your Tailnet…`
Empty: `No Hosts found` / `TailCloud finds Hosts automatically on your Tailnet. If none appear, check that Tailscale ACLs or a firewall aren't blocking port 47800.`
Footer note: `Browsing needs the Host reachable. Files are not cached offline.`

### 4.2 Host → Shared Folders
Header: `← Devices` / `<Host name>` / `Online` badge.
- Folder rows: name + `Open`.
- Missing share: name + `Unavailable` badge + `This folder's Taildrive share is missing on the Host. It is not removed automatically.`
- Empty: `This Host has no Shared Folders yet.`
- Loading: `Loading Shared Folders…`

### 4.3 File browser
Header: `← <Host name>` / `<Shared Folder name>` **[Upload]** **[New folder]** **[Refresh]**
Table: Name / Size / Modified / `⋯`. Row menu: **Download / Open**, **Rename**, **Delete**.
- **Download / Open:** `Opens with your system's default app. No in-app preview or editing.`
- **Upload:** native multi-select picker: `Select one or more files to upload to this folder.`
- **New folder dialog:** `New folder` → `Folder name` → **[Cancel]** **[Create]**
- **Rename dialog:** `Rename <name>` → `New name` → **[Cancel]** **[Save]**
- **Delete dialog:** `Delete <name>?` → `This permanently deletes the item from the Shared Folder. There is no trash or undo.` → **[Cancel]** **[Delete]** (destructive)
- Empty folder: `This folder is empty` / `Upload files or create a folder.`
- Loading: `Loading folder…`

No move, copy, batch operations, in-app preview, editing or offline cache.

---

## 5. Unavailable and error states

| State | Placement | Headline / message | Action |
|---|---|---|---|
| Tailscale off (Host or Client) | Banner under header | `Tailscale is off. Start Tailscale to reach your Tailnet.` | **[Recheck]**; links to `tailscale.com/download` only when Tailscale is missing |
| Port 47800 busy (Host) | Blocking screen | `Port 47800 is in use` / `TailCloud needs port 47800 on your Tailscale address so other Devices can find this Host. Another program is using it; TailCloud will not switch ports. Free the port and try again.` | **[Recheck]** (`Checking port 47800…`; `Port 47800 is still in use.`) |
| Taildrive unreachable (Client) | Inline error panel | `Taildrive is unreachable` / `TailCloud couldn't reach Taildrive on this Device. No fallback transport is used.` | **[Retry]** |
| Taildrive access denied / missing policy grant (Client) | Blocking error panel, distinct from unreachable and missing share | `Not permitted to read this Host's Shared Folders` / `This Device is not permitted to read the Host's Shared Folders. The Host Owner needs to add the member-only Tailnet policy grant shown in the Host's setup step, then save the policy.` | **[Retry]** |
| Missing share (Client) | Folder row badge | `Unavailable` / `This folder's Taildrive share is missing on the Host. It is not removed automatically.` | None |
| Host offline / no offline cache (Client) | Full-panel state | `<Host name> is offline` / `Files aren't cached offline, so this folder can't be browsed right now.` | **[Retry]** |
| Funnel ports all taken (Host) | Host banner / settings | `Public Share Links are unavailable` / `Ports 443, 8443 and 10000 are in use by other services. Free one and recheck.` | **[Recheck]** |
| Disk nearly full (Host, Slice 03 prep) | Banner | `Low disk space on this Host` / `Drop Link uploads are refused when free space would fall below 1 GB or 5%.` | None |

No silent fallback transport, no automatic port switch, no auto-delete of missing shares.

---

## 6. Confirmed decisions

1. **One-window role model.** Host and Client share one desktop window and one rail. A Device with Shared Folders attached shows Shared Folders first plus Other hosts; a Device with none shows Devices first. Both surfaces stay reachable because one Device can be both Host and Client. Build the rail once for #21/#22.
2. **Policy snippet.** The exact #8 live-probe, member-only shape in §2.4 is the single authority, everywhere. Its entries are merged into the existing `nodeAttrs` and `grants` arrays and are never applied by the app.
3. **Funnel step.** Skippable (`Maybe later`) and marked **Slice 03 (#23)**; #20 must not block attaching a folder on Funnel. The only command shown/copied is the explicit chosen-port form `tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port>`, where TailCloud supplies the chosen free Funnel port and loopback link server port. Never invoke Funnel with omitted ports or any `reset` command.
4. **Links area / Links tab.** Reserved Slice 03 placeholders only: #20/#22 render the area/tab and its empty/placeholder state, with sample rows explicitly labelled Slice 03 fixtures. No link controls or activity log in Slice 02.
5. **Access-denied state (review B3).** A Client permission failure is its own blocking state (§5), never an empty folder or a transient network error; it points to the member-only Tailnet policy grant from the Host's setup step and offers **Retry**.
