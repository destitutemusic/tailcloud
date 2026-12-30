# OS support-floor matrix

Per ADR 0001 and ADR 0006. TailCloud v1 builds and ships on these platforms;
the release workflow (`.github/workflows/release.yml`) builds the artifacts
below.

| Platform | Support floor (ADR 0001) | Architecture | Artifact | Signing status at no-account boundary | Verification |
| --- | --- | --- | --- | --- | --- |
| Windows desktop | Windows 10 1809 (build 17763) or newer | x64 | NSIS `.exe` (`*-setup.exe`) | Unsigned (no Authenticode/Azure Trusted Signing account yet) | Built on `windows-latest` CI; SmartScreen warning expected until the owner adds a certificate — see `docs/release-signing-secrets.md` |
| macOS desktop | macOS 13 Ventura or newer | Universal (arm64 + x86_64) | `.dmg` (installer) and `.app.tar.gz` (updater bundle) | Unsigned (no Developer ID certificate/notarisation yet) | Built on `macos-latest` CI; Gatekeeper warning expected until signed/notarised — see `docs/release-signing-secrets.md` |
| Linux desktop | Ubuntu 22.04+ / Fedora 38+ class with `webkit2gtk-4.1` | x86_64 | `.AppImage` (also updater bundle) and `.deb` | No OS code signing required; updater artifact is minisign-signed | Built on `ubuntu-22.04` CI |
| Android | Android 10 (API 29) or newer | arm64-v8a release APK | `.apk` | Signed with owner keystore from CI secrets when set; otherwise CI generates an ephemeral release keystore (installable, but not stable-update-compatible across runs) | Built and signed on `ubuntu-latest` CI; install on an Android 10+ device is an owner/QA check |
| iOS | iOS 16 or newer | Simulator arm64 (CI simulator build); device lane separate | Simulator `.app` zipped (release workflow); device build via TestFlight/App Store lane | Simulator build is unsigned debug; TestFlight/App Store requires owner Apple Developer Program credentials | Simulator build on `macos-latest` CI; TestFlight/App Store is an owner-gated, separate lane — see `docs/release-ios-testflight.md` |
| Tailscale | 1.64+ (tested against 1.104) | n/a | n/a | n/a | Existing host/service tests and reference-host checks |

## Notes

- The release workflow runs on `v*` tags and on manual `workflow_dispatch`
  only (including the macOS and iOS jobs; there is no pull-request or branch
  push trigger). Public-repository standard runners are used.
- Desktop installers and the iOS simulator build are built **unsigned** at
  this boundary. macOS and Windows users will see Gatekeeper/SmartScreen
  warnings until the account-dependent signing steps in
  `docs/release-signing-secrets.md` are completed.
- Android release APKs are signed; the owner should configure the persistent
  Android keystore secrets so future releases update the same installed app.
- Linux AppImage is the updater bundle on Linux; Windows NSIS `.exe` and
  macOS `.app.tar.gz` are the updater bundles on those platforms. The `.dmg`
  is for manual installation. See `docs/release-checklist.md` for the asset
  and manifest layout.
