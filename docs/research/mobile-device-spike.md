# Mobile device spike — 47800 listener and Host announcements

Status: **pending on real iOS and Android devices.** Loopback seams and CI
mobile builds are verified in this repository; no physical-device or
simulator/emulator run has been performed on this build host (Linux with no
Android SDK/NDK/JDK, no Rust Android/iOS targets, and no macOS/Xcode).

Related contracts: ADR 0001 (one Tauri 2 app; mobile compiles the Host out),
ADR 0002 (Taildrive cleartext endpoints and ATS/cleartext opt-in), ADR 0004
(mobile 47800 listener, Host announcements, node-id pinning, `tsnet`
fallback).

## What the implementation relies on

- A mobile Client listens on TCP port **47800** while the app is open and
  accepts `POST /tailcloud/v1/hello` with the six-field `HelloPayload`
  (`appId`, `protocolVersion`, `role: "host"`, `displayName`, `nodeId`,
  `magicDnsName`). The listener ignores foreign/malformed markers and rate
  limits repeated probes per source IP.
- A desktop Host announces `POST /tailcloud/v1/hello` to online
  member-owned peers' Tailscale IPs on port 47800 at startup, on peer-state
  change and every ~30 s (bounded concurrency, ~800 ms timeout, best effort,
  no retries).
- The mobile Hosts list is memory-only while the app is open. A Host is
  pinned by its first announced `nodeId`; a later different `nodeId` for the
  same MagicDNS name is held as `pendingNodeId` and requires explicit
  confirmation before the pin/connection updates. Pins persist across app
  restarts in a JSON file in the app data directory (not the Host SQLite
  store, which is compiled out on mobile).
- Hosts are marked Offline after two missed announcement cycles (~75 s
  without a hello) and stay listed with last seen. No offline cache of files
  or Hosts survives closing the app.
- Mobile file access uses Taildrive WebDAV at
  `http://100.100.100.100:8080` and discovers `<tailnet>/<machine>/<share>`
  by walking the WebDAV root `/` (no LocalAPI `status`/`whois` CLI on
  mobile). Link Requests use the Host's 47800 routes via
  `http://<host.magicDnsName>:47800` and remain `whois`-gated on the Host.
- Platform config: Android network-security-config allows cleartext only for
  `100.100.100.100` and `ts.net` (base cleartext off), minSdk 29; iOS ATS has
  `NSExceptionDomains` for `100.100.100.100` and `ts.net` (no blanket
  `NSAllowsArbitraryLoads`), minimum iOS 16.0, document types for open-in.

## Pass/fail exit criteria (run on both iOS and Android hardware)

Run the same checklist on an iPhone (iOS 16+) and an Android 10+ device that
are signed into the same Tailnet as a desktop Host with a named Shared
Folder. Record pass/fail and evidence (screenshots, Tailscale status, log
line) on GitHub issue #28.

1. **Foreground listener reachable**: while TailCloud is open and in the
   foreground on the phone, the Host can reach
   `http://<phone-tailscale-ip>:47800/tailcloud/v1/hello` (for example a
   probe returns 404/405 from the listener rather than connection refused).
   PASS / FAIL.
2. **Host discovered**: the desktop Host (running TailCloud with at least
   one Shared Folder) announces at startup or within one ~30 s cycle; the
   phone's **Hosts** screen lists the Host's display name with **Online**
   within 60 s, with no manual address entry. PASS / FAIL.
3. **Named Host opens**: tapping **Open** on the discovered Host lists its
   Shared Folders over Taildrive without a LocalAPI call on the phone; a
   missing Taildrive policy grant shows the explicit access-denied panel
   with the policy hint, never a silent empty folder. PASS / FAIL.
4. **Offline and recovery**: backgrounding or closing TailCloud for more
   than ~75 s marks the Host **Offline** with last seen (or removes it from
   memory after app restart); reopening the app and receiving a new hello
   returns it to **Online**. PASS / FAIL.
5. **Node-id pinning**: first hello pins the Host's node id; a same-id
   hello refreshes Online/last seen silently. Reinstalling/re-keying the
   Host (or presenting a different node id for the same MagicDNS name)
   shows the **Host identity changed** confirmation. **Don't connect** keeps
   the old pin and does not open the Host; **Trust this Host** updates the
   pin and allows opening; closing/reopening the app keeps the confirmed
   pin. PASS / FAIL.
6. **File actions over Taildrive**: browse files/folders with sizes and
   modified time; download/open with the OS default app; upload via the
   file picker and via the OS share sheet into the app (shared files appear
   in the banner and upload to the open Shared Folder); new folder; rename;
   delete with confirmation. PASS / FAIL.
7. **Link Requests and My requests**: Share → Request a link offers only
   the Host's policy-allowed kinds/expiry and required password; a granted
   request returns a copyable URL served by the Host's link server; denials
   show the Host's reason; My requests lists the Client's own links for the
   current Shared Folder and reflects active/expired/revoked after Host
   changes. PASS / FAIL.
8. **Cleartext/ATS**: Taildrive requests to `100.100.100.100:8080` and
   Link Requests to `http://<host>:47800` succeed on-device under the
   platform cleartext/ATS settings (no blanket cleartext). PASS / FAIL.
9. **Host absent**: no Host onboarding, local Shared Folders, Links tab,
   settings hosting or 47800 Host service is reachable on the phone.
   PASS / FAIL.

**Spike passes only if every criterion passes on both platforms.** If any
criterion fails, record the exact failure and implement the ADR 0004
fallback (embedded `tsnet` node per app) as a follow-up before relying on
mobile discovery in a release. `tsnet` is not built in #28.

## Verified locally / in CI for #28

- `cargo test --workspace` loopback seams:
  - real `HostAnnouncer` POST to the real `MobileListener` on loopback:
    valid six-field hello accepted, Host listed with name/node id/last seen;
    same-id refresh; Offline after missed cycles; Online on recovery;
    malformed/non-host markers rejected and repeated probes rate-limited.
  - node-id pinning: first pin, same-id refresh, changed-id pending prompt,
    reject keeps old pin, confirm updates pin, and file-backed pins survive
    listener/app restart.
  - mobile Taildrive root `/` discovery against the WebDAV stub with
    non-email tailnet fixture, then browse/download/upload/mkdir/rename/delete
    using the discovered tailnet/machine context.
  - mobile Link Request policy/submit/list round trip remains the #27
    `LinkRequestClient` against the real 47800 service (no client-side fallback
    on 404).
- Vitest: mobile Hosts screen (empty/list/online/offline, node-id change
  dialog confirm/reject, no Host controls), OS share-sheet intake banner and
  upload hook, Client file actions and Link Requests/My requests on mobile.
- CI:
  - Android job builds a debug APK on `ubuntu-latest` with JDK 17,
    Android SDK platform 36 / build-tools 36 / NDK 27 and Rust Android
    targets, and is configured to upload it as the
    `tailcloud-android-debug-apk` artifact. At delivery time the build
    produced `app-universal-debug.apk`, but the upload step failed because
    the repository's GitHub Actions artifact storage quota was exhausted
    (external to the repo); the owner/operator must free storage or wait for
    quota recalculation and re-run the job before the APK can be installed
    from the artifact.
  - iOS job builds the simulator app on `macos-latest` with XcodeGen and
    Rust `aarch64-apple-ios-sim`, without signing (passed in CI on
    `c0cc57b`).
- These prove the code compiles for both mobile targets with the Host
  compiled out and that the protocol seams behave on loopback. They do not
  prove Tailscale app/VPN behaviour on a physical phone, OS share-sheet
  intent delivery outside the seam, or real-device cleartext/ATS.

## Pending on a real device / owner

- Install the Android debug APK from the CI artifact (or a signed release
  APK built with the owner's keystore in #30) on an Android 10+ device.
- Run the iOS simulator build in Xcode simulator, then a TestFlight build
  with the owner's Apple credentials (#30) on an iOS 16+ device.
- Complete every criterion above on both platforms and record the result
  on issue #28. Until then the spike result is **not passed**.
- Note that custom (non-`ts.net`) MagicDNS suffixes are not in the narrow
  cleartext allowlists; a tailnet using a custom domain needs an additional
  scoped exception (or a documented decision to broaden the rule) before
  on-device cleartext checks on that tailnet.
