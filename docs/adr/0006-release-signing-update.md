# Release, signing and update plan

TailCloud v1 ships desktop builds directly — a signed Windows NSIS `.exe` (x64), a universal macOS `.dmg` (Developer ID signed, notarised, hardened runtime) and Linux `.AppImage` + `.deb` (x86_64) — and Android as a signed `.apk` for direct install for now (Google Play later). iOS is a separate TestFlight/App Store lane using the owner's Apple credentials, outside the `v*` GitHub workflow. Every release is a SemVer tag on `destitutemusic/tailcloud` on GitHub Releases, carrying the artifacts, checksums and the Tauri updater manifest `latest.json`; signing identities belong to the product owner (Apple Developer Program for the iOS lane, our own Android keystore, a Windows OV certificate or Azure Trusted Signing), and GitHub Actions builds and signs desktop + Android on the tag.

## Consequences

- **Desktop updates**: the Tauri updater verifies a signed `latest.json` fetched over HTTPS (public key embedded in the app); auto-update is on by default with a restart prompt; no silent downgrade; a failed update check never blocks the app.
- **Mobile updates**: iOS through the separate TestFlight/App Store lane; Android APK users install the next APK from the releases page until Play distribution exists.
- **Pipeline** (GitHub Actions on a `v*` tag): Windows runner builds and signs the installer, macOS runner builds and notarises the `.dmg`, Ubuntu runner builds AppImage + `.deb`, the Android job signs the APK with the keystore from CI secrets; the workflow drafts a GitHub Release with artifacts, checksums and `latest.json`, which is then promoted.
- **Channels**: stable only in v1; pre-releases use GitHub pre-release tags (`v1.0.0-rc.N`) and TestFlight for iOS.
- **Release checklist**: tests pass, version bumped, changelog entry, smoke launch on each desktop OS. No website is needed for v1 — the GitHub Releases page is the download page.
- Signing keys and credentials live in the owner's accounts and CI secrets, never in the repo.
