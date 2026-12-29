# Security audit — TailCloud v1 (ADR 0005 verification pass)

Status: **local loopback-seam audit complete; reference-host and real-device
checks remain pending with the owner** (see "Not verified / manual checks").
Scope: ADR 0005 security, privacy and threat model over the v1 code on this
branch (#19–#28), plus fixes and regression tests for the gaps found.

Related contracts: `docs/adr/0005-security-privacy-model.md`,
`docs/adr/0003-public-link-transport.md`, `docs/spec.md` (Share Link model and
access controls), `docs/adr/0002-taildrive-integration.md`.

## Verification method

- Loopback HTTP seam against the real `start_link_server` and
  `start_host_service` with real temp Shared Folders, real SQLite store, real
  Argon2id, real ZIP/streaming and rate limiter, fake Tailscale/Funnel adapters
  and an injected clock. No mocked web framework or permission checks.
- Source, manifest and filesystem inspection for data-directory permissions,
  bind addresses and absence of telemetry/phone-home.
- `cargo test --workspace -- --test-threads=2`, `cargo clippy --workspace
  --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `pnpm lint`,
  `pnpm typecheck`, `pnpm test`, `pnpm build`, `git diff --check` on this
  branch (results recorded on the PR).

## Control-by-control matrix (ADR 0005)

Legend: VERIFIED = exercised by a loopback seam test and passing; FIXED =
gap found, fixed with a regression test; MANUAL = requires the owner's
reference host/browser/device; NOTED = inspected, not a code gap.

### Public link hardening

| Control | Implementation | Evidence / tests | Status |
| --- | --- | --- | --- |
| 128-bit CSPRNG tokens in path only | `SHARE_LINK_TOKEN_BYTES = 16`, `SHARE_LINK_TOKEN_LENGTH = 22`, `generate_token` via `getrandom` and base64url (`crates/tailcloud-core/src/links.rs`) | `share_links.rs::link_creation_listing_revoke_and_expiry_use_real_store` asserts 22 chars from the base64url alphabet; `recipient_url` puts token only in `/s/<token>` path | VERIFIED |
| Unknown, expired, revoked links show the same "This link is no longer available." page | `handle_link_request` returns `unavailable_page()` for missing/expired/revoked and non-active kinds (`links.rs`) | `share_links.rs::link_server_routes_pages_streaming_zip_headers_and_confinement` (page + file, status/body equal to unknown); `share_links.rs::link_server_password_prompt_cookie_sessions_file_zip_and_invalidation` (revoked/expired/missing protected links same 404, no password prompt, no cookie) | VERIFIED |
| Constant-time token lookup | `Store::find_share_link_by_token_constant_time` scans all links and compares with `constant_time_eq` without early return (`crates/tailcloud-core/src/store.rs`) | `share_links.rs::link_creation_listing_revoke_and_expiry_use_real_store` (found and missing lookup); source inspection of scan/compare loop | VERIFIED (functional; timing not statistically benchmarked) |
| Rate limits 60/min, burst 30 per IP on public link routes | `RATE_LIMIT_BURST = 30`, `RATE_LIMIT_REFILL_PER_SEC = 1`, `AuthState::allow_request`, applied in `link_dispatch` to `/s` and `/s/...` GET/POST (`links.rs`) | `share_links.rs::rate_limit_is_token_bucket_60_per_minute_burst_30_per_xff_ip` (burst 30, 31st 429, other IP unaffected, split GET file/page, refill 1/s, 60 s refill cap, XFF-absent fallback); `share_links.rs::drop_upload_rate_limit_applies_to_page_and_u_using_xff` (page and `/u` share the bucket, 429 before file creation) | VERIFIED |
| Lockout 5 wrong passwords per link+IP → 1 min doubling to 15 min | `LOCKOUT_THRESHOLD = 5`, `LOCKOUT_BASE_SECS = 60`, `LOCKOUT_CAP_SECS = 900`, `AuthState::record_password_failure` / `lockout_remaining` / reset on correct password (`links.rs`) | `share_links.rs::password_lockout_is_per_link_and_xff_ip_and_doubles_to_cap` (5 cycles 1/2/4/8/15 min, correct password blocked while locked, per-link and per-IP isolation, reset after successful auth, XFF absent fallback); `share_links.rs::drop_upload_password_gate_lockout_and_cookie_scope` | VERIFIED |
| Passwords stored as Argon2id hashes with per-link salt; never plaintext or logged | `hash_link_password` (Argon2id, 16-byte `getrandom` salt), PHC string stored in `share_links.password_hash`; `verify_link_password` reads stored params (`links.rs`) | `share_links.rs::password_set_change_remove_stores_only_argon2id_hashes_and_invalidates_sessions` (PHC `$argon2id$` format, fresh salt, plaintext absent from DB bytes); `drop_link_creation_requires_folder_target_and_reuses_password_funnel_model` | VERIFIED |
| Short-lived HttpOnly cookie scoped to `/s/<token>`, 1 hour, session invalidation | `PASSWORD_SESSION_TTL_SECS = 3600`; `session_cookie_header` sets `Path=/s/<token>; Max-Age=3600; HttpOnly; SameSite=Lax; Secure`; session token random 32 bytes, only SHA-256 hash stored (`links.rs`, `store.rs`) | `share_links.rs::link_server_password_prompt_cookie_sessions_file_zip_and_invalidation` (path/HttpOnly/Secure/Max-Age/SameSite, cross-link rejection, 3599 s valid, 3601 s expired, password change/removal invalidates sessions); `share_links.rs::drop_upload_password_gate_lockout_and_cookie_scope` | VERIFIED + FIXED Secure flag |
| Upload file-name sanitisation (no separators, NUL, `.`/`..`, control chars) | `sanitize_upload_filename` rejects empty/`.`/`..`, path separators, NUL/control chars, >255 bytes (`links.rs`) | `share_links.rs::drop_page_uploads_lands_files_collisions_sanitisation_and_download_links_unaffected` (path traversal, backslash, `.`/`..`, NUL, control, whitespace-only, 256-byte name rejected; no file/part left) | VERIFIED |
| `.part` streaming, atomic rename, collision naming, cleanup on abort and startup | `PartFileGuard` random `.tailcloud-upload-*.part` created with `create_new`, streamed chunks, `hard_link` + unlink finalize (atomic/no clobber), collision suffix `(1)`, `Drop` removes uncommitted temp, `cleanup_orphaned_upload_parts` on startup | `share_links.rs::drop_page_uploads_...` (collision names, multiple files); `share_links.rs::drop_upload_streams_large_file_cleans_aborted_and_startup_orphans` (3 MiB stream, abort cleanup, startup orphan cleanup, non-TailCloud `.part` files preserved); `share_links.rs::drop_upload_concurrency_is_four_per_link_and_same_name_uploads_are_atomic` (same-name concurrent uploads intact) | VERIFIED |
| Disk floor `max(1 GiB, 5% of total)` on uploads | `required_free_floor`, preflight and per-chunk projected available space check in `handle_upload` (`links.rs`) | `share_links.rs::drop_upload_disk_floor_uses_larger_of_one_gib_or_five_percent` (10 GiB→1 GiB, 100 GiB→5 GiB, preflight refusal, mid-stream crossing 507, success above floor) | VERIFIED |
| At most 4 concurrent uploads per link | `MAX_UPLOADS_PER_LINK = 4`, `acquire_upload_permit`/`UploadPermit` drop release (`links.rs`) | `share_links.rs::drop_upload_concurrency_is_four_per_link_and_same_name_uploads_are_atomic` (4 held, 5th 429, other link unaffected, release frees permit, abort releases) | VERIFIED |
| Drop uploads labelled untrusted (Recipient page and Host surface); no AV scanning claimed | `render_drop_upload_page` "Uploads are untrusted and are not antivirus-scanned in v1."; `ShareFlow.tsx`, `LinksTab.tsx`, `RequestLinkDialog.tsx` labels | `share_links.rs::drop_page_uploads_...` asserts page text; `apps/tailcloud/src/App.test.tsx` Vitest cases for drop warning/labels (`enables Drop Link ... labels untrusted uploads`, etc.) | VERIFIED |
| Path confinement, symlink-escape refusal, no directory listings | `parse_relative_segments`, `decode_segment`, `resolve_existing_under` canonicalize and require `starts_with(root)`; `list_visible_files` only files in target; `collect_zip_files` skips symlinks and re-checks canonical inside root; unknown paths plain 404 (`links.rs`) | `share_links.rs::link_server_routes_pages_streaming_zip_headers_and_confinement` (encoded traversal 404, symlink download refused and absent from listing/zip, symlink target/folder link creation rejected as `InvalidTarget`, directory path 404, `/`, `/s`, `/s/abc/unknown`, `/unknown` plain 404, zip traversal-free) | VERIFIED |
| Response headers on link pages/files/errors: CSP self-only + hash, nosniff, X-FrameOptions DENY, Referrer-Policy no-referrer, Cache-Control no-store, HSTS | `content_security_policy` (style + inline upload-script sha256, no `unsafe-inline`, no wildcards), `security_headers` applied by `link_dispatch` to every response including 404/429/303/401/507 | `assert_security_headers` helper asserts all six headers and is called on pages, files, zip, prompts, redirects, 429s, 404s, upload errors across `share_links.rs`; CSP contract clarification below | VERIFIED at loopback seam; MANUAL on reference host |
| HSTS verified on reference host | Header always emitted by `security_headers` (`max-age=31536000; includeSubDomains`) | Loopback tests assert header; owner must check over the public Funnel URL in a browser | MANUAL (pending) |

### Tailnet and local boundaries

| Control | Implementation | Evidence / tests | Status |
| --- | --- | --- | --- |
| 47800 Host service binds only Tailscale IP; nothing on LAN | Desktop `ensure_host_service_state` builds bind addrs from `status.tailscale_ips` and port 47800; `start_host_service` now refuses wildcard/multicast; binding fails without port switch (`desktop.rs`, `service.rs`) | `service_discovery.rs::link_server_refuses_non_loopback_and_host_service_binds_only_configured_address` (rejects `0.0.0.0` for link server and Host service; starts loopback-configured seam); `host_service_start_reports_port_in_use_and_recovers`; desktop source inspection; existing desktop smoke uses fake loopback Tailscale IP | VERIFIED at seam + source review; reference-host check MANUAL |
| Link server binds only `127.0.0.1` | `start_link_server` rejects non-loopback; desktop passes `127.0.0.1:0` (`links.rs`, `desktop.rs`) | `service_discovery.rs::link_server_refuses_non_loopback_and_host_service_binds_only_configured_address`; desktop source check | VERIFIED |
| Every 47800 route except GET hello requires `whois`; member only; tagged/guests rejected; headers never identity | `host_dispatch` calls `authenticate` before routing; `authenticate` uses TCP peer IP `whois`, rejects tags, empty login, non-member user ID, fails closed; `host_dispatch` never reads identity headers; hello GET is the sole unauthenticated route | `service_discovery.rs::host_service_gate_allows_member_and_rejects_guest_tagged_and_unknown_callers` (member allowed; guest, tagged, whois error, status failure all 403; unknown path and link-request routes gated; new spoofed `X-Forwarded-For`/`X-Real-IP`/`Forwarded`/`Tailscale-User-Login` still 403 and whois receives only TCP loopback IP); `host_service_hello_is_six_field_and_shares_payload_with_mobile_listener` | VERIFIED |
| `whois` LoginName is the identity authority; headers never grant identity | `CallerAuth { login_name }` from `whois`; used for Link Request ownership and logs; no header parsing in `service.rs` dispatch | `host_workflow.rs::caller_attribution_uses_whois_login_name`; `service_discovery.rs::link_request_routes_...`, `client_link_request_ownership_isolation_and_host_status_changes_reflect_in_lists`, `granted_link_request_is_a_unified_live_link_managed_by_the_host_and_alerts`; new header-spoof case in gate test | VERIFIED |
| Trusted `X-Forwarded-For` first entry for rate limits/logs; `Forwarded`/`X-Real-IP` ignored; absent XFF → `127.0.0.1` | `recipient_ip` parses first XFF entry only; used for rate key, lockout key and `LinkEvent.recipient_ip`; never identity (`links.rs`) | `share_links.rs::recipient_ip_uses_only_the_trusted_forwarded_for_header`; rate/lockout fallback assertions (above); `share_links.rs::link_server_logs_downloads_zip_uploads_xff_interruptions_and_alerts` (download/zip/upload logs record XFF IP or `127.0.0.1` without XFF, X-Real-IP ignored) | VERIFIED |
| Taildrive access follows Tailscale grants (autogroup:member→autogroup:self guided snippet) | Host/Taildrive contract documented; Taildrive server policy is Tailscale, not TailCloud; TailCloud never weakens grants | Existing `taildrive_client.rs` seam tests for WebDAV base/path and `host_workflow.rs` attach/remove; no TailCloud-side grant bypass in source review | VERIFIED/source review; real Tailscale grant behavior on reference host MANUAL |
| Public link server uses XFF only for rate/logs, never identity | `recipient_ip` only feeds rate/lockout/log fields; access decisions use link token/password session (`links.rs`) | Source inspection + tests above (`login_name` on public link logs stays `None`) | VERIFIED |

### Privacy and local data

| Control | Implementation | Evidence / tests | Status |
| --- | --- | --- | --- |
| No telemetry, analytics, crash reporting, phone-home; no TailCloud servers | No analytics/crash SDK in `Cargo.toml`, `apps/tailcloud/package.json` or source; outbound traffic only loopback/Tailscale LocalAPI, tailnet peer hello announcements, Taildrive `100.100.100.100:8080` and user-opened Tailscale URLs; frontend has no `fetch`/XHR/WebSocket/sendBeacon/external scripts/icons (local `@fontsource`) | Source/manifest inspection (`grep` for telemetry/fetch/http endpoints); existing tests exercise only loopback + fake adapters; frontend `App.test.tsx` UI copy "No telemetry" | VERIFIED by inspection (no runtime egress monitor test) |
| Tokens, password hashes, activity logs, settings stay in local data directory with owner-only permissions (0600) | SQLite file chmod `0600` in `Store::open`; app data dir `0700` via `prepare_private_data_dir` (desktop + mobile); mobile node-id pin file written atomically `0600` with dir `0700`; no user-agent/cookie tracking columns stored (only event, name, size, completed, recipient IP, LoginName) | `host_workflow.rs::store_file_is_owner_only` (db 0600, dir 0700); `host_workflow.rs::prepare_private_data_dir_tightens_existing_directory_and_creates_new_one` (pre-existing 0755 → 0700); `service_discovery.rs::mobile_listener_persists_node_pins_across_restarts_and_confirm_reject` (pin file 0600, parent 0700); store schema inspection | VERIFIED + FIXED |
| Logs cleared by Host Owner | `clear_link_log` / Host UI clear action scoped to link; logs stored locally only | Existing `share_links.rs::host_management_edits_...` / frontend tests cover log viewing/clearing; source inspection | VERIFIED |
| No app-level encryption beyond OS; no API keys/service credentials | Plain SQLite/local files; no credentials in repo; Tailscale sign-in stays with Tailscale | Manifest/source inspection; existing onboarding copy | VERIFIED (docs advise full-disk encryption) |
| Updates signed manifest (v2.1/#30) | Not implemented yet; out of scope for #29 (future #30) | Not present in dependencies/config | NOT IN SCOPE / future #30 |

## Gaps found and fixed in this pass

1. **Public link session cookie was only `Secure` when a client-supplied
   `X-Forwarded-Proto: https` header was present** (`links.rs`
   `request_is_https` + `session_cookie_header`). A link requested through
   Funnel without that header (or with a stripped/forged header) received a
   non-`Secure` cookie. Fixed: `session_cookie_header` always emits `Secure`
   (public links are served only through Tailscale Serve/Funnel HTTPS on a
   loopback-bound server); `request_is_https` removed. Regression:
   `share_links.rs::link_server_password_prompt_cookie_sessions_file_zip_and_invalidation`
   now asserts `Secure` without any proxy header and `drop_upload_password_gate_lockout_and_cookie_scope`
   continues to assert it.
2. **Mobile Host node-id pin file and app data directory permissions**:
   `FileHostPinStore::write_map` used `fs::write` (umask default, typically
   `0644`) and did not enforce owner-only directory/file modes, and the app
   shells did not tighten a pre-existing app data directory (e.g. created
   0755 by an OS or earlier install). Fixed: `prepare_private_data_dir` creates
   and chmods the data directory `0700` on Unix, called by desktop and mobile
   startup; `FileHostPinStore` writes the temp file with `0600` and renames
   atomically, removing the temp on failure, and tightens its parent dir.
   Regression: `host_workflow.rs::prepare_private_data_dir_tightens_existing_directory_and_creates_new_one`
   and Unix mode assertions in `service_discovery.rs::mobile_listener_persists_node_pins_across_restarts_and_confirm_reject`.
3. **Host 47800 service accepted wildcard/multicast bind addresses** from its
   config; desktop currently derives addresses from `TailscaleIPs`, but a
   malformed status or future caller could bind `0.0.0.0`. Fixed:
   `start_host_service` refuses unspecified/multicast addresses. Regression:
   `service_discovery.rs::link_server_refuses_non_loopback_and_host_service_binds_only_configured_address`
   (also proves link server rejects non-loopback and Host service listens only
   on the configured loopback seam address).

No controls were weakened or removed. Existing tests/contracts remain green.

## Newly added seam coverage (previously untested or partial)

- Link server non-loopback bind rejection and Host service configured-address
  bind + wildcard refusal (`service_discovery.rs` new test).
- Symlink targets escaping the Shared Folder rejected at Download and Drop
  link creation, in addition to serving refusal/zip exclusion
  (`share_links.rs::link_server_routes_pages_streaming_zip_headers_and_confinement`).
- Upload filename whitespace-only and >255-byte rejection
  (`share_links.rs::drop_page_uploads_...`).
- Password cookie always `Secure` without trusting `X-Forwarded-Proto`
  (`share_links.rs`).
- Host service ignores spoofed identity/forwarding headers and sends only the
  TCP peer address to `whois` (`service_discovery.rs::host_service_gate_...`).
- Pre-existing app data directory tightened to `0700`; mobile pin file `0600`
  (`host_workflow.rs`, `service_discovery.rs`).
- XFF present/absent for limits, lockout and logs, `Forwarded`/`X-Real-IP`
  ignored, first-entry grouping (`recipient_ip`, rate/lockout/log tests
  above).

## Contract notes / reviewed #28 QA notes

- **CSP wording clarification (recorded contract):** CSP external origins are
  `'self'`-only plus a `sha256-` hash for the inline stylesheet. The existing
  implementation also hashes the inline upload script; the actual policy is
  kept intact (`default-src 'self'; style-src 'self' 'sha256-…'; script-src
  'self' 'sha256-…'; img-src 'self'; base-uri 'none'; form-action 'self';
  frame-ancestors 'none'`). No CSP broadening or weakening was made.
- **X-Forwarded-For trusted-proxy contract:** per ADR 0005 and the task
  contract, the first `X-Forwarded-For` entry is treated as written by the
  local `tailscaled` Serve/Funnel proxy; extra entries do not change the key
  and `Forwarded`/`X-Real-IP` are ignored. The link server only binds
  loopback, so a remote client cannot reach it directly.
- **#28 QA notes reviewed (not ADR 0005 gaps in this scope):**
  - Android manifest uses Tauri's generated `${usesCleartextTraffic}`
    placeholder (debug `true`), but `android:networkSecurityConfig` is present
    with `base-config cleartextTrafficPermitted="false"` and only
    `100.100.100.100` + `ts.net` domains permitted; on minSdk 29 the network
    security config governs cleartext. On-device verification remains pending.
  - Silent pin-file write failure: write errors are still best-effort for the
    non-blocking #28 note; permissions/atomic temp cleanup fixed here.
  - iOS security-scoped open-in confirmation and share-sheet cache cleanup are
    real-device/OS behaviors outside ADR 0005 loopback verification; remain
    pending real-device checks.
- **Mobile discovery listener** (`0.0.0.0:47800` on the phone) is the
  phone-side Client presence listener, a different surface from the desktop
  Host 47800 service; it accepts only unauthenticated hello presence and
  ignores the payload for Link Requests (never trusts it).

## Not verified / manual checks pending with the owner

1. **Reference Host bind check:** on the reference Host with Tailscale
   running, start TailCloud with a Shared Folder and verify port 47800 listens
   only on the Host's Tailscale IP (`tailscale ip -4`), not `0.0.0.0`/LAN
   (`ss -ltnp | grep 47800`), and that the link server listens only on
   `127.0.0.1` (`ss -ltnp | grep tailcloud` / configured port). Also confirm
   Tailscale Serve/Funnel target remains `http://127.0.0.1:<link_port>`.
2. **Reference Host HSTS/browser check:** fetch a public Funnel Share Link
   over HTTPS and confirm the browser receives
   `Strict-Transport-Security: max-age=31536000; includeSubDomains` (plus CSP,
   `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
   `Referrer-Policy: no-referrer`, `Cache-Control: no-store`) and that the
   password cookie shows `Secure; HttpOnly; SameSite=Lax; Path=/s/<token>` with
   expiry ~1 h. Confirm an HTTP Funnel request redirects/upgrades per
   Tailscale's HTTPS serving.
3. **Real Tailscale behavior:** confirm that `tailscaled` Serve/Funnel sets
   the trusted first `X-Forwarded-For` entry as assumed (and that client
   headers cannot spoof it through Funnel), that `whois` returns member
   LoginName on the real 47800 host, and that Taildrive grants behave as
   documented in the guided ACL snippet.
4. **Real devices (#28):** Android APK install / iOS simulator + TestFlight
   listener, Tailscale VPN, cleartext/ATS, OS share sheet and open-in flows
   remain pending; see `docs/research/mobile-device-spike.md` and issue #28.
5. **Windows/macOS/iOS builds parity:** not runnable on this Linux host; rely
   on CI when available (GitHub Actions account billing/storage quota was an
   external blocker for #28; check current CI status on the PR).
