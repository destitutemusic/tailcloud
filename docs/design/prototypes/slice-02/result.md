# Design handoff — Slice 02 desktop Host and Client UI prototypes (finalized)

Queue row: `qitem-20261228114710-82a882bfcf3948ea`
Branch: `docs/slice-02-design` in worktree `/tmp/tailcloud-design` → PR to `main`: https://github.com/destitutemusic/tailcloud/pull/32 (open, not merged).

## Files

- `brief.md` — finalized design brief: visual direction, React/TS/Vite/Tailwind layout and component notes, screen-by-screen copy, microcopy for empty/loading/error/confirmation states, confirmed decisions, and all unavailable states including Client access-denied.
- `prototype.html` — self-contained interactive HTML/CSS/JS prototype with 30 screens, grouped selector, clickable in-app navigation, keyboard ←/→, `#<screen-id>` deep links, and working Copy snippet / Copy command actions.
- `result.md` — this handoff.

No application code; no edits to `docs/spec.md`, ADRs, `GLOSSARY.md` or flows. The shared worktree's #19 work is untouched.

## Confirmed decisions applied

1. **One-window role model.** Host and Client share one desktop window and one rail. A Device with Shared Folders shows them first plus Other hosts; a Device without shows Devices first. Both surfaces stay reachable because one Device can be both Host and Client (brief §4, §6.1; shell navigation in `prototype.html`).
2. **Policy snippet — exact #8 live-probe, member-only** (brief §2.4, §6.2; `POLICY` in `prototype.html`; repeated here):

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

   These entries are merged into the existing policy arrays and are never applied by the app. **[Copy snippet]** copies that exact JSON.
3. **Funnel step — skippable, Slice 03 (#23).** #20 must not block attaching a folder on Funnel. The screen badge, eyebrow, status and note mark `SLICE 03 · #23`. Every command occurrence uses `tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port>`, where TailCloud supplies the chosen free Funnel port and loopback link server port. Funnel is never invoked with omitted ports and no `reset` command appears. **[Copy command]** copies that exact explicit command.
4. **Links area / Links tab — Slice 03 placeholders only.** #20/#22 render the reserved area/tab and its empty/placeholder state. Sample active-link rows in the prototype are explicitly labelled **Slice 03 fixtures**, including the active-link count in the Quit warning dialog; no link controls or activity log are presented as Slice 02 functionality.
5. **Access-denied state (review B3).** New Client screen `#taildrive-access-denied` and brief §5 row, distinct from `Taildrive unreachable` and `Missing share`. It tells the Client this Device is not permitted to read the Host's Shared Folders, points to the member-only Tailnet policy grant from the Host's setup step, and offers **Retry**. Reachable from the `nas-mini · Access denied` row in `#client-hosts` and from the `#taildrive-access-denied` screen selector entry.
6. **Copy alignment.** Replaced the broader all-Devices phrasing with "your Devices on this Tailnet" (brief §3.1, `#host-home-empty`).

## Flows and states covered

- **First run (Host):** Welcome (`#welcome`), Tailscale missing/off (`#ts-missing`), Attach a folder + native picker description (`#attach`), creating-share loading (`#attach-loading`), guided policy step (`#policy`), one-time Funnel step marked Slice 03 (#23) (`#funnel`).
- **Host Home:** empty (`#host-home-empty`), populated Shared Folders with reserved Links area and Other hosts (`#host-home`), settings defaults (`#host-settings`), remove-folder confirmation (`#remove-confirm`), Quit warning with active links (`#quit-warn`).
- **Host Shared Folder view:** Contents from local filesystem (`#host-folder`), empty folder (`#host-folder-empty`), Links tab placeholder (`#host-folder-links`).
- **Client desktop flow:** Hosts list online/offline-with-last-seen + access-denied row (`#client-hosts`), empty "No hosts found" (`#client-hosts-empty`), discovery loading (`#client-hosts-loading`), Host → Shared Folders with missing-share row (`#client-folders`), file browser with Name/Size/Modified and actions (`#client-files`), empty folder (`#client-files-empty`), New folder / Rename / Delete dialogs (`#new-folder`, `#rename`, `#delete-confirm`).
- **Unavailable states:** Tailscale off banner on Host (`#ts-off-host`) and Client (`#ts-off-client`), port 47800 busy (`#port-busy`), Taildrive unreachable + Retry (`#taildrive-unreachable`), **Taildrive access denied / missing policy grant + Retry (`#taildrive-access-denied`)**, Host offline / no offline cache (`#host-offline`, `#no-offline-cache`).

## Key layout decisions

- "Instrument panel" direction: warm paper `#F4F1EA`, ink `#16211F`, signal orange `#D9532F` for primary actions, 1px hairlines; `Archivo` UI + `IBM Plex Mono` for paths/share names/snippets/metadata + `Newsreader` italic for the single Welcome line.
- Desktop window 980 × 620 min (880 min width), 216px left rail + 56px header + 24px content padding on an 8px grid; first run uses a centred 520px column with a 4-segment progress rule and no rail.
- Dialogs 420px, 1px ink border, 3px semantic left rule, Cancel default focus on destructive; banners sit directly under the header with a 3px semantic left rule; tables 44px rows with mono right-aligned Size/Modified.
- Glossary terms used literally in all copy (Host, Device, Tailnet, Shared Folder, Share Link, Recipient, Link Request, Host Owner); avoided *server*, *node*, *peer*, *machine*, *cloud*.

## Verification by effect (observed)

- Headless Brave + CDP: **30 screens** rendered non-empty with a visible title, **0 console/runtime errors**, **0 broken `data-go` links**.
- `JSON.parse(POLICY)` succeeded; policy shape check confirmed `["*"]`/`drive:access`, `autogroup:admin`/`drive:share`+`drive:access`, `src: autogroup:member` → `dst: autogroup:self`.
- Clicking **Copy snippet** copied text exactly equal to `POLICY` and equal to the displayed snippet (both exact #8 JSON).
- Clicking **Copy command** copied exactly `tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port>`, equal to the displayed `#funnel-cmd` text (HTML-escaped placeholders so the browser does not swallow `<chosen-port>` / `<link-port>`).
- Funnel screen badge/status/note marked `SLICE 03 (#23)`; access-denied screen contains the permission message, member-only policy grant pointer and **Retry**; `host-home-empty` contains "your Devices on this Tailnet"; `host-home` links rows labelled `Slice 03 fixture`.
- Folder-wide grep found **0 bare Funnel commands**, no old all-Devices phrasing, and no old member-to-member policy snippet.
- Defect caught during this verification and fixed before delivery: `<chosen-port>` / `<link-port>` in the displayed command were parsed as HTML tags; escaped for display while copying exact raw text.
