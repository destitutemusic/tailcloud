# Design handoff — Slice 03 Public Share Links prototypes (#23–#27)

Queue row: `qitem-20261228195437-5e22f7b11bc923da`
Branch: `docs/slice-03-design` from latest `origin/main` (`03728e9`, includes merged PR #36/#22) in worktree `/home/user/Projects/tailcloud-wt-design-03` → PR to `main`: https://github.com/destitutemusic/tailcloud/pull/37 (open, not merged).

## Files (new files under `docs/design/prototypes/slice-03/` only)

- `brief.md` — design brief: visual direction for desktop host UI and server-rendered Recipient web pages; exact microcopy for every empty/loading/error/confirmation/result state; contract gaps and open questions.
- `prototype.html` — interactive single-file prototype with 20 screens, grouped selector, clickable navigation, keyboard ←/→, `#<screen-id>` deep links, and working Copy link / Copy command actions.
- `result.md` — this handoff.

No edits to `docs/design/prototypes/slice-02/*`, `docs/spec.md`, ADRs, `GLOSSARY.md`, flows, package files or application code. The clean main checkout `/home/user/Projects/tailcloud` is untouched.

## Flows and states covered

- **#23 Share sheet:** Contents → Share choice (`#contents-share-menu`), Download Link form with optional label, expiry 1/7/30 days/Never (default 7 days) and online-only warning (`#share-sheet`), loading (`#share-loading`), created state with copyable `https://<machine>.<tailnet>.ts.net[:port]/s/<token>` URL and `Copied to clipboard` (`#share-created`), creation failure (`#share-error`), Drop Link form reserved for #25 (`#share-sheet-drop`).
- **#23 Funnel guidance and errors:** explicit chosen-port command `tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port>` with Copy command, `Checking Funnel access…`, `Funnel isn't enabled for this Tailnet yet.`, `Maybe later`, 443/8443 Serve-private handlers stay private and no reset command (`#funnel-approval`); all-ports-taken `Public Share Links are unavailable` / `Ports 443, 8443 and 10000 are in use by other services. Free one and recheck.` (`#funnel-ports-taken`); Tailscale off banner (`#ts-off-banner`); Host offline warning on create (`#host-offline-warn`).
- **#23 Links tab:** empty state with later-ticket reservations (`#links-empty`), active/expired/revoked rows with target, permission, expiry, status, Copy and Revoke plus online-only note (`#links-list`), revoke confirmation (`#revoke-confirm`), and #26/#27 detail fixture (`#link-detail-later`).
- **#23 Recipient web pages (server-rendered HTML):** file page with name, size and Download (`#recipient-file`); folder page with individual downloads and `Download all (.zip)` (`#recipient-folder`); identical `This link is no longer available.` page for unknown, expired and revoked tokens (`#recipient-unavailable`); Host-offline behaviour note — browser/Tailscale error or 502, no queueing or relay fallback (`#recipient-offline`).
- **Later-ticket screens clearly marked:** #24 password prompt + throttled retry (`#recipient-password-later`); #25 Drop Link upload with multiple files, progress, success, untrusted-upload label and no folder listing (`#recipient-drop-later`).

## Key layout decisions

- Same "instrument panel" palette as Slice 02 (`#F4F1EA` paper, `#16211F` ink, `#D9532F` signal, hairline rules, Archivo + IBM Plex Mono) for the desktop host UI.
- Recipient pages use minimal standalone server-rendered HTML: max-width 560px, wordmark + rule only, no app rail/nav/account UI. **CSP is `self` only (ADR 0005), so Recipient pages use inline CSS and a system font stack — no external fonts, scripts or assets.**
- Share sheet 460px dialog with radio expiry group and `--warn` online-only callout; Links tab 44px rows with status badges and Copy/Revoke; Recipient button `--signal` 38px height.
- Links tab badge shows active link count (not revoked and not expired); Funnel mount exists only while at least one active link exists.

## Verification by effect (observed)

- Headless Brave + CDP (`node /tmp/tc-verify-03.mjs`): **20 screens** rendered non-empty with a visible title, **0 console/runtime errors**, **0 broken `data-go` links**. One defect caught and fixed during verification: two inert rail items had `data-go` targets with no screens; they are now non-clickable.
- Verified in-browser: **Copy command** copied exactly `tailscale funnel --bg --https=<chosen-port> http://127.0.0.1:<link-port>`, matching the displayed `#funnel-cmd` text; **Copy link** copied exactly `https://omarchy.destitutemusic.ts.net:10000/s/k7Qp2vRm9Xw4pL2q` and displayed `Copied to clipboard`.
- Verified Recipient content: `This link is no longer available.`, `Q3 report.pdf` / `2.4 MB` / `Download`, `Download all (.zip)`, password lockout copy (`Too many incorrect attempts. Try again in 1 minute.`), untrusted-upload label and no folder-contents listing; 0 `script`, external stylesheet or `img` elements on Recipient pages.
- Visually inspected screenshots of `#share-sheet`, `#links-list`, `#recipient-folder`, `#funnel-approval`; fixed wrapping of the long Funnel command field (`#funnel-cmd`) after inspection.
- Folder-wide grep: 0 bare Funnel commands and 0 reset commands.
- `git diff --check` clean; PR docs checks to be confirmed on the PR.

## Open questions (recorded in `brief.md` §7, not blocking)

1. **Password field in #23 share sheet:** flow §3 lists `optional password` in one combined step; #23's acceptance criteria cover Download Links without password UI and #24 owns password protection. Smallest choice: #23 renders label + expiry + online-only warning; password is a `#24` later-ticket field.
2. **Last activity on the #23 Links tab:** flow §2/−#26 include last activity and expiry transitions via injected clock; #23 renders active/expired/revoked status from live state without edit/log controls.
3. **Recipient `Shared with you` subtitle:** not specified verbatim; neutral context line with no sender identity or metadata leak.
4. **Drop Link untrusted label on the Host surface:** ADR 0005 requires the label on the Recipient page and Host surface; #23 creates no Drop Links, so the Host label is reserved for #25's share sheet.

## Later-ticket placeholders (not #23 functionality)

`#24` password prompt/lockout, `#25` Drop Link form and upload page, `#26` edit label/expiry/password, activity log, desktop alerts, log clearing, per-folder Link Request settings, `#27` Client Request a link and My requests.
