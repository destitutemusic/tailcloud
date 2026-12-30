# iOS TestFlight / App Store lane

iOS is a **separate lane** from the `v*` GitHub release workflow, per ADR
0006. The release workflow builds only an unsigned iOS **simulator** app
(`pnpm --filter @tailcloud/app tauri ios build --debug --no-sign --ci --target aarch64-sim`)
for CI verification; it has no iOS distribution job and no App Store /
TestFlight upload automation.

## Current status (no-account boundary)

- **Verified in CI:** the simulator build compiles and links on
  `macos-latest` in `.github/workflows/release.yml` (packaged as
  `TailCloud-ios-simulator.zip`). The same command is in `ci.yml`.
- **Not verified / owner-gated:** device builds, code signing, archive
  export, TestFlight upload and App Store submission require the owner's
  Apple Developer Program account and credentials. The owner does not have an
  Apple Developer account at the #30 boundary; the steps below are the exact
  path for enabling it later.

## Owner prerequisites

1. Apple Developer Program membership and an App Store Connect app record for
   bundle id `app.tailcloud` (display name **TailCloud**).
2. An Apple Distribution certificate + App Store provisioning profile (or
   Xcode automatic signing with the team), and an App Store Connect API key
   (Issuer ID, Key ID, `.p8`) or Apple ID app-specific password for upload.
3. A Mac with Xcode (or a macOS CI runner) and the Rust iOS targets:

   ```sh
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
   ```

4. The iOS project is generated at `apps/tailcloud/src-tauri/gen/apple`
   (Tauri 2.13 path). Re-generate with XcodeGen:

   ```sh
   pnpm --filter @tailcloud/app tauri ios init   # only if regenerating the project
   cd apps/tailcloud/src-tauri/gen/apple
   xcodegen generate --spec project.yml
   ```

5. Build/archive the device app with the owner's signing identity/team:

   ```sh
   pnpm --filter @tailcloud/app tauri ios build --release --target aarch64 \
     --config '{"bundle":{"iOS":{"developmentTeam":"<TEAM_ID>"}}}'
   ```

   Open `apps/tailcloud/src-tauri/gen/apple/tailcloud.xcodeproj` in Xcode if
   archiving manually, or add a separate signed Xcode archive/export step.

6. Upload the exported `.ipa` to TestFlight/App Store Connect with Xcode
   Organizer or `xcrun altool` / `xcrun notarytool`-equivalent tooling using
   the owner's App Store Connect API key. Keep credentials in the owner's
   account or a separate CI environment; never commit them.

## Secrets for a future signed iOS lane (names only)

If the owner later adds a separate iOS workflow or signed job, the secrets
would be named:

| Secret | Purpose |
| --- | --- |
| `APPLE_TEAM_ID` | Apple Developer team id |
| `APPLE_DISTRIBUTION_CERTIFICATE` | Base64 `.p12` Apple Distribution certificate |
| `APPLE_DISTRIBUTION_CERTIFICATE_PASSWORD` | Password for that `.p12` |
| `APPLE_PROVISIONING_PROFILE` | Base64 App Store provisioning profile |
| `APPLE_APP_STORE_CONNECT_KEY_ID` | App Store Connect API key id |
| `APPLE_APP_STORE_CONNECT_ISSUER_ID` | App Store Connect issuer id |
| `APPLE_APP_STORE_CONNECT_PRIVATE_KEY` | Contents of the `.p8` API key |

These are not consumed by the current `release.yml`; they are the owner's
checklist for the separate signed lane.

## Device behaviour to verify once owner credentials exist

- Tailnet discovery/hello on a real iOS device on the same Tailnet as a
  named desktop Host while the app is open.
- Taildrive browse/download/upload over Tailscale on iOS (ATS exceptions are
  scoped to `100.100.100.100` and `ts.net` in `Info.ios.plist`), plus iOS
  open-in / share-sheet intake.
- Link Requests and My requests over the Host's 47800 app service.
- Tailscale VPN/permission prompts and the App Store review requirements
  noted in ADR 0001 (guideline 4.2 / 4.2.3(i) for a Tailscale-dependent
  client).
