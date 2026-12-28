# Cross-platform app stacks for TailCloud v1 (Windows, macOS, Linux, Android, iOS)

**Date:** 2026-12-28
**Status:** Research notes, not decisions. No stack is selected here; this feeds the grilling session.

## Scope and method

- **Question:** which stacks can ship one codebase across Windows, macOS, Linux, Android and iOS for TailCloud v1 — a desktop host with a background file service and system tray, native mobile apps, Tailscale CLI/LocalAPI integration, and Taildrive (WebDAV) client support — compared on footprint, platform capabilities and store rules, WebDAV/client support, signing and update, and how well coding agents can build them.
- **Product assumptions (from the assignment and `docs/idea.md`):** desktop hosts a background file service with system tray; all five platforms also act as clients; tailnet file access uses Taildrive (WebDAV); external links use Tailscale Funnel.
- **Primary sources:** official framework documentation, store policies, platform security documentation, first-party package pages, and the official Electron release artifact API. All fetched 2026-12-28 unless noted. Tailscale behaviour was checked against Tailscale's official Taildrive and tsnet documentation and the repo note [`docs/research/tailscale-transport-facts.md`](tailscale-transport-facts.md) (dated 2026-12-27).
- **Versions/current state noted in the sources:** Tauri 2 (2.0 stable 2024-10-02); Electron v45.8.2 (released 2026-12-18); Flutter docs reflect 3.50; JetBrains KMP/Compose desktop tray docs updated 2026-08-18; .NET MAUI supported-platforms page updated 2026-09-08; Android 16 / API 36 target requirement takes effect 2026-08-31; Apple App Review Guidelines fetched 2026-12-28.
- **Not tested:** no prototype was built. Mobile cleartext exceptions, Taildrive HTTP from a custom iOS app, and tailscaled LocalAPI from a sandboxed macOS app were not run on devices. Resolve those in the verification spikes before an ADR.
- **Labels:** **FACT** = verified from a cited primary source; **UNCERTAIN** = sources conflict, are indirect, or need device/prototype confirmation; **COULD NOT VERIFY** = not found in the primary sources checked. Absence of a documented limit is not proof that no limit exists. **JUDGEMENT** = reasoned recommendation, not a cited fact.

---

## 1. What the stack actually has to do

- **FACT — desktop host scope:** Taildrive supports hosting shares only on Linux, macOS and Windows; iOS and Android can access shares but cannot share directories themselves. ([Taildrive docs](https://tailscale.com/docs/features/taildrive); [transport facts](tailscale-transport-facts.md))
- **FACT — Taildrive endpoint:** the Tailscale client runs a WebDAV server at `100.100.100.100:8080` while connected; shares have the global path `/<tailnet>/<machine>/<share>`; the connection is HTTP-only (encrypted inside Tailscale's WireGuard tunnels). ([Taildrive docs](https://tailscale.com/docs/features/taildrive))
- **FACT — who serves WebDAV:** Taildrive's WebDAV server is part of the Tailscale client, not an app library. TailCloud's desktop host configures shares and Serve/Funnel through the Tailscale CLI or LocalAPI; the app itself does not need to implement a WebDAV server, only a WebDAV/HTTP client plus a local HTTP backend for Funnel. ([Taildrive docs](https://tailscale.com/docs/features/taildrive); [transport facts](tailscale-transport-facts.md))
- **FACT — desktop Tailscale control:** Serve/Funnel configuration and Taildrive share commands live in `tailscaled`; on the reference host Serve already owns 443/8443, leaving only Funnel port 10000. A desktop host must invoke the `tailscale` CLI or the LocalAPI over its Unix socket, with the privilege limits documented in the transport note. ([transport facts](tailscale-transport-facts.md); [Tailscale Serve docs](https://tailscale.com/docs/features/tailscale-serve); [Tailscale Funnel docs](https://tailscale.com/docs/features/tailscale-funnel))
- **FACT — mobile client path:** Taildrive's mobile access path is the Taildrive WebDAV endpoint at `100.100.100.100:8080` while Tailscale is running; Android requires a WebDAV-compatible file browser that supports HTTP, and iOS uses the Files app integration. ([Taildrive docs](https://tailscale.com/docs/features/taildrive))
- **COULD NOT VERIFY — mobile LocalAPI/CLI:** Tailscale's official docs checked do not document a CLI or LocalAPI exposed by the iOS or Android Tailscale apps to third-party apps. Treat mobile as a WebDAV/HTTP client of the Taildrive endpoint, not as a manager of `tailscaled`.
- **Consequence:** the stack must cover three desktop OSes (tray, background/daemon, subprocess/Unix-socket/LocalAPI, local HTTP server) and two mobile OSes (native app UI, WebDAV HTTP client, mobile store rules) from one codebase.

---

## 2. Platform coverage from one codebase

| Stack | Windows | macOS | Linux | Android | iOS | Five from one codebase? | Key source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Tauri 2** | Yes | Yes | Yes | Yes | Yes | **Yes** | [Tauri 2.0 release](https://v2.tauri.app/blog/tauri-20/), [start](https://v2.tauri.app/start/) |
| **Electron** | Yes | Yes | Yes | No | No | **No** — desktop only | [Electron README](https://github.com/electron/electron/blob/v45.8.2/README.md) |
| **Flutter** | Yes | Yes | Yes | Yes | Yes | **Yes** | [supported platforms](https://docs.flutter.dev/reference/supported-platforms), [desktop](https://docs.flutter.dev/platform-integration/desktop) |
| **React Native** | Out-of-tree partner | Out-of-tree partner | No | Yes | Yes | **No** — core is Android/iOS | [RN](https://reactnative.dev/), [out-of-tree platforms](https://reactnative.dev/docs/out-of-tree-platforms) |
| **.NET MAUI** | Yes | Yes (Mac Catalyst) | No | Yes | Yes | **No** — no Linux | [MAUI supported platforms](https://learn.microsoft.com/en-us/dotnet/maui/supported-platforms) |
| **Kotlin Multiplatform + Compose** | Yes (Desktop JVM) | Yes (Desktop JVM) | Yes (Desktop JVM) | Yes | Yes | **Yes** (Compose stable Android/iOS/desktop) | [KMP FAQ](https://kotlinlang.org/docs/multiplatform/faq.html), [stability](https://kotlinlang.org/docs/multiplatform/supported-platforms.html) |
| **Native per platform** | Yes | Yes | Yes | Yes | Yes | **No** — one codebase per platform | [SwiftUI](https://developer.apple.com/documentation/swiftui), [Jetpack Compose](https://developer.android.com/develop/ui/compose), [WinUI 3](https://learn.microsoft.com/en-us/windows/apps/winui/winui3/), [GTK](https://docs.gtk.org/) |
| **Hybrids** | Yes | Yes | Yes | Yes | Yes | **No** — two or more stacks/codebases | combinations below |

- **FACT — Tauri 2 platforms:** the 2.0 release defines Tauri as targeting desktop (macOS, Linux, Windows) and mobile (iOS, Android); current docs call it "all major desktop and mobile platforms". ([Tauri 2.0 release](https://v2.tauri.app/blog/tauri-20/); [Tauri start](https://v2.tauri.app/start/))
- **FACT — Electron platforms:** each Electron release provides macOS, Windows and Linux binaries; there is no iOS/Android runtime. ([Electron README](https://github.com/electron/electron/blob/v45.8.2/README.md))
- **FACT — Flutter platforms:** Flutter 3.50 supports Android, iOS, Windows, macOS, Debian and Ubuntu Linux, plus web. ([supported platforms](https://docs.flutter.dev/reference/supported-platforms))
- **FACT — React Native platforms:** React Native's own docs are Android/iOS; React Native Windows and React Native macOS are listed as partner out-of-tree platforms, and no official Linux platform is listed. React Native Skia is a renderer, not a full Linux app platform. ([RN](https://reactnative.dev/); [out-of-tree platforms](https://reactnative.dev/docs/out-of-tree-platforms))
- **FACT — .NET MAUI platforms:** officially Android, iOS, macOS via Mac Catalyst, and Windows via WinUI 3; Linux is not in the supported-platform list. ([MAUI supported platforms](https://learn.microsoft.com/en-us/dotnet/maui/supported-platforms))
- **FACT — Kotlin Multiplatform platforms:** core KMP lists Android, iOS and Desktop (JVM) as Stable; Compose Multiplatform is Stable for Android, iOS and desktop (Linux, macOS, Windows). ([KMP stability](https://kotlinlang.org/docs/multiplatform/supported-platforms.html); [KMP FAQ](https://kotlinlang.org/docs/multiplatform/faq.html))
- **Hybrid options:** Electron desktop + React Native/Flutter mobile; Tauri desktop + Flutter mobile; MAUI for Windows/macOS/mobile + Avalonia/GTK for Linux; native UIs per platform over a shared Rust/Go core (or embedded Tailscale via `tsnet`/`libtailscale`). All of these trade "one codebase" for two or more UIs/build pipelines.

---

## 3. Footprint

- **FACT — Tauri:** uses the system webview instead of bundling a browser engine; the docs state a minimal Tauri app can be less than 600 KB. Real apps grow with Rust dependencies and assets. On Linux, builds require system WebKitGTK 4.1 and tray/indicator development libraries (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`). ([Tauri start](https://v2.tauri.app/start/); [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/))
- **FACT — Electron:** bundles Chromium and Node.js in every app ([Electron README](https://github.com/electron/electron/blob/v45.8.2/README.md)). Official v45.8.2 release archives are **115.6 MB** (macOS arm64 zip), **119.6 MB** (macOS x64), **118.5 MB** (Linux x64) and **151.3 MB** (Windows x64) before app code. ([Electron release API](https://api.github.com/repos/electron/electron/releases/latest), v45.8.2)
- **FACT — Flutter:** release bundles are self-contained and include all code/assets; the official app-size docs' sample IPA reports **5.4 MB compressed / 13.7 MB uncompressed** (an example output, not a minimum or a desktop measurement). Flutter provides `--analyze-size` for Android, iOS, Linux, macOS and Windows. ([Flutter app size](https://docs.flutter.dev/perf/app-size))
- **FACT — Kotlin Multiplatform desktop:** Compose's native distribution packages a self-contained app with all necessary Java runtime components via `jpackage`, using `jlink` to bundle only required modules; package size depends on configured modules. Desktop formats are `.dmg`/`.pkg` (macOS), `.exe`/`.msi` (Windows), `.deb`/`.rpm` (Linux); cross-compilation is not supported — each format must be built on a compatible OS. ([Compose native distribution](https://www.jetbrains.com/help/kotlin-multiplatform-dev/compose-native-distribution.html))
- **FACT — .NET MAUI:** runtime choice affects size; iOS/Mac Catalyst release builds use Mono Full AOT by default (Mono AOT "still includes the Mono runtime" and "larger app size than JIT-only builds" is listed as a disadvantage of Mono AOT); NativeAOT can produce smaller apps with pattern restrictions. ([MAUI runtimes and compilation](https://learn.microsoft.com/en-us/dotnet/maui/deployment/runtimes-compilation?view=net-maui-11.0))
- **UNCERTAIN — React Native:** no fixed framework size was found in the official docs checked; a release includes the native app, JS bundle and runtime. Do not quote a single number without measuring a real build.
- **JUDGEMENT — native:** uses OS frameworks and no cross-platform runtime, so it is smallest per platform, but the cost is separate builds and UI code.

---

## 4. Platform capabilities and integration

### 4.1 System tray

- **FACT — Tauri:** first-party tray via the `tray-icon` feature and `TrayIcon`/`TrayIconBuilder`; no extra plugin needed. Documented platform gaps: Linux tray mouse events are unsupported (icon/context menu still work), `setTooltip` is not supported on Linux, and `setTitle` is not supported on Windows. ([Tauri system tray](https://v2.tauri.app/learn/system-tray/))
- **FACT — Electron:** built-in `Tray` API; Linux uses StatusNotifierItem with a `GtkStatusIcon` fallback and activation semantics vary by desktop environment; macOS uses template images. ([Electron Tray](https://www.electronjs.org/docs/latest/api/tray))
- **FACT — Flutter:** the official desktop docs cover Windows/macOS/Linux builds and plugins, but no first-party tray API was found; `tray_manager` is a third-party package for Flutter desktop (macOS/Windows/Linux) built on a shared C++ nativeapi core. It reports macOS/Windows clicks; Linux still reports no tray icon clicks and opens the menu from the panel. ([Flutter desktop](https://docs.flutter.dev/platform-integration/desktop); [tray_manager](https://pub.dev/packages/tray_manager))
- **FACT — Kotlin Multiplatform:** Compose Multiplatform for desktop has a first-party `Tray()` composable (and a tray-without-window mode) with platform-specific menu/click behaviour; `isTraySupported` must be checked because not every desktop environment has a system tray. ([Compose tray and notifications](https://kotlinlang.org/docs/multiplatform/compose-desktop-tray.html))
- **COULD NOT VERIFY — .NET MAUI:** the official MAUI documentation checked lists no first-party system-tray API; tray/notification-area integration needs platform-specific code or a third-party package.
- **UNCERTAIN — React Native desktop:** tray support comes from the out-of-tree Windows/macOS projects or native modules, not from React Native core; Linux has no official platform.
- **FACT — native:** each platform has its own tray/notification-area API; native work is required per OS.

### 4.2 Background service, subprocesses and Tailscale CLI/LocalAPI

- **FACT — subprocess spawning is available on every desktop stack:** Tauri has an official `shell` plugin and `sidecar` support for bundling external binaries with target-triple names ([Tauri sidecar](https://v2.tauri.app/develop/sidecar/); [Tauri plugin list](https://v2.tauri.app/plugin/)); Electron runs on Node.js and can spawn child processes ([Node child_process](https://nodejs.org/api/child_process.html)); Flutter/Dart has `Process` ([Dart Process](https://api.dart.dev/dart-io/Process-class.html)); .NET has `System.Diagnostics.Process` ([.NET Process](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.process?view=net-11.0)); Kotlin/JVM has `ProcessBuilder` ([Java ProcessBuilder](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/lang/ProcessBuilder.html)); native apps can call OS APIs directly.
- **FACT — Tauri mobile subprocess limits:** the Tauri shell plugin on Android and iOS "only allows to open URLs via `open`"; the dialog plugin does not support folder picking on Android/iOS. Mobile cannot use the desktop sidecar/CLI path. ([Tauri shell](https://v2.tauri.app/plugin/shell/); [Tauri dialog](https://v2.tauri.app/plugin/dialog/))
- **COULD NOT VERIFY — framework-provided OS service manager:** no framework-provided OS service installer was found in the docs checked, so a "background file service" that survives logout/reboot and runs as a system service must be packaged separately (systemd/launchd/Task Scheduler), or the app must remain a logged-in tray app. Tauri's sidecar can bundle a daemon binary; Electron/Flutter/MAUI/KMP can spawn a bundled daemon, but install/update/keep-alive is app-specific. This is an architecture decision, not a framework feature.
- **FACT — Tailscale control is a desktop concern:** the app can shell out to `tailscale` or call LocalAPI over the daemon socket; LocalAPI write access is restricted to root/operator/local admin depending on OS, and `tailscale set --operator` allows a non-root user to manage Serve/Funnel port targets but not to serve files/directories. ([transport facts](tailscale-transport-facts.md); [Tailscale Serve docs](https://tailscale.com/docs/features/tailscale-serve); [Tailscale CLI reference](https://tailscale.com/docs/reference/tailscale-cli))
- **FACT — Funnel local backend:** Serve/Funnel reverse-proxy to a local backend; `--set-path` strips the mount prefix, and identity headers are only injected for tailnet HTTP traffic (not public Funnel traffic). The stack needs to host a loopback HTTP server and bind it to `127.0.0.1`. ([transport facts](tailscale-transport-facts.md); [Serve docs](https://tailscale.com/docs/features/tailscale-serve); [Funnel docs](https://tailscale.com/docs/features/tailscale-funnel))
- **COULD NOT VERIFY — mobile CLI/LocalAPI:** no CLI/LocalAPI path is documented for mobile; Taildrive access is through the Tailscale client's HTTP endpoint (`100.100.100.100:8080`) while Tailscale is running. ([Taildrive docs](https://tailscale.com/docs/features/taildrive))

### 4.3 WebDAV client support

- **FACT — Taildrive is plain HTTP WebDAV:** the endpoint is `http://100.100.100.100:8080`, not HTTPS; some Android WebDAV clients that require HTTPS will not work. ([Taildrive docs](https://tailscale.com/docs/features/taildrive))
- **FACT — Tauri:** `tauri-plugin-http` is supported on Windows, Linux, macOS, Android and iOS; it exposes a Rust `reqwest` re-export and a JS `fetch`-like API. ([Tauri HTTP client](https://v2.tauri.app/plugin/http-client/))
- **FACT — Flutter:** Dart has `webdav_client` (uses `dio`), listed for Android, iOS, Linux, macOS and Windows, with read directory, make/delete/rename/copy, download, upload and cancel operations. ([webdav_client](https://pub.dev/packages/webdav_client))
- **FACT — Electron/Node:** the `webdav` npm package is a Node.js WebDAV client (v5.12.0, published 2026-12-03); usable in Electron's main process. ([webdav npm](https://www.npmjs.com/package/webdav))
- **FACT — .NET / Kotlin / native:** general HTTP stacks exist (`.NET HttpClient`, Ktor/OkHttp on Kotlin/JVM, URLSession on Apple platforms); WebDAV is implemented with HTTP methods/extensions on top of them. ([.NET HttpClient](https://learn.microsoft.com/en-us/dotnet/api/system.net.http.httpclient?view=net-11.0); [Ktor requests](https://ktor.io/docs/client-requests.html); [URLSession](https://developer.apple.com/documentation/foundation/urlsession); [Android cleartext guidance](https://developer.android.com/privacy-and-security/risks/cleartext-communications))
- **UNCERTAIN — React Native:** no first-party or clearly maintained React Native WebDAV client was verified in the sources checked; it would need a JS HTTP client compatible with RN or a native module.
- **FACT — macOS/Windows/Linux clients:** Taildrive's own docs cover Finder (macOS), Windows WebDAV access, `davfs2` (Linux), Material Files (Android) and the iOS Files app; all require Tailscale to be running on both sides. ([Taildrive docs](https://tailscale.com/docs/features/taildrive))

### 4.4 Mobile cleartext HTTP is a stack-level issue

Taildrive is HTTP-only at `100.100.100.100:8080`, so every mobile client must get past the OS cleartext policy for that address.

- **FACT — Android:** apps targeting API 28+ default `android:usesCleartextTraffic` to `false`; platform HTTP stacks (URLConnection, Cronet, OkHttp) enforce HTTPS by default. Android's docs explicitly note Ktor is unlikely to enforce these restrictions. `usesCleartextTraffic` is deprecated and ignored for apps targeting API 38+, so use a Network Security Configuration that permits cleartext for the Taildrive host (verify whether the `domain` matcher accepts the literal IP; otherwise scope cleartext via `base-config`). ([Android application element](https://developer.android.com/guide/topics/manifest/application-element); [Android cleartext communications](https://developer.android.com/privacy-and-security/risks/cleartext-communications); [Network security configuration](https://developer.android.com/privacy-and-security/security-config))
- **FACT — iOS:** App Transport Security blocks cleartext HTTP by default for high-level URL loading; exceptions are configured in `Info.plist`. `NSExceptionDomains` accepts domain names, IP addresses and CIDR ranges on iOS 17/macOS 14 and later; older releases' support for an IP-address key is not established by the source checked. ATS does not apply to lower-level networking interfaces such as Network/CFNetwork, where the app owns the security. ([Apple ATS](https://developer.apple.com/documentation/security/preventing-insecure-network-connections); [NSExceptionDomains](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity/nsexceptiondomains))
- **FACT — Flutter:** Flutter explicitly disables insecure HTTP on iOS and Android and throws `StateException("Insecure HTTP is not allowed by platform: <host>")`; the policy is changed at build time through the platform config (`Info.plist` / Android network security config), not at runtime; desktop/web are unaffected. ([Flutter network policy](https://docs.flutter.dev/release/breaking-changes/network-policy-ios-android))
- **UNCERTAIN — Tauri mobile:** Tauri's HTTP plugin uses Rust `reqwest` rather than the OS URL loading stack, so it may not be subject to the same ATS/cleartext enforcement; the docs checked do not state this, and Google Play policy still expects secure traffic. Verify on device and configure a specific cleartext exception for `100.100.100.100` rather than assuming a bypass.
- **UNCERTAIN — iOS raw endpoint from a custom app:** Tailscale says Taildrive must be running to access shares at `100.100.100.100:8080` and documents iOS Files integration; whether a third-party app's own HTTP client can reach the endpoint on every supported iOS version (with ATS exception) needs a device prototype, especially for iOS 15/16.

---

## 5. Store rules, signing and update

### Apple (iOS App Store and Mac App Store)

- **FACT — enrollment/tooling:** App Store distribution requires Apple Developer Program enrollment; Tauri's docs quote US$99/year and state a macOS machine is required to build/upload iOS, with Xcode for iOS archiving. ([Tauri App Store](https://v2.tauri.app/distribute/app-store/); [Tauri iOS signing](https://v2.tauri.app/distribute/sign/ios/))
- **FACT — iOS self-contained/no downloaded code (2.5.2):** apps must be self-contained in their bundles, may not read/write data outside the designated container, and may not download, install or execute code that introduces or changes features. Mobile in-app self-updating of executable code is therefore out; desktop updaters are fine outside the store. ([Apple App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), 2.5.2)
- **FACT — iOS minimum functionality (4.2):** apps should include features/content/UI that "elevate it beyond a repackaged website"; 4.2's title is Minimum Functionality. This is a live review risk for webview-first UIs (Tauri/Electron-style), lower for Flutter/RN/MAUI/KMP/native. ([Apple App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), 4.2)
- **FACT — iOS dependent-on-another-app rule (4.2.3(i)):** "Your app should work on its own without requiring installation of another app to function." TailCloud's mobile client is designed around the Tailscale app/VPN. **UNCERTAIN:** whether Apple applies this strictly to a Tailscale-dependent utility, and whether standalone local features are enough. This must be treated as an App Review risk, not ignored. ([Apple App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), 4.2.3(i))
- **FACT — iOS background rule (2.5.4):** multitasking apps may use background services only for their intended purposes (VoIP, audio, location, task completion, local notifications, etc.). Apple's background execution docs describe apps entering the background and moving to the suspended state. A persistent background file host on iOS is not a viable v1 design; mobile is client-only. ([Apple App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), 2.5.4; [Apple background execution](https://developer.apple.com/documentation/uikit/about-the-background-execution-sequence))
- **FACT — Mac App Store extra rules (2.4.5):** Mac App Store apps must be appropriately sandboxed, packaged with Xcode, self-contained, may not auto-launch or run code at startup/login without consent, may not spawn processes that continue after the user quits without consent, may not download/install standalone code, and may not escalate to root. ([Apple App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), 2.4.5)
- **FACT — Mac App Store sandbox guidance:** Tauri's App Store guide requires App Sandbox entitlements; Electron's guide says Mac App Store apps must run under App Sandbox and only the MAS build of Electron runs under App Sandbox. ([Tauri App Store](https://v2.tauri.app/distribute/app-store/); [Electron MAS guide](https://www.electronjs.org/docs/latest/tutorial/mac-app-store-submission-guide))
- **COULD NOT VERIFY — Mac App Store + Tailscale:** whether a sandboxed Mac App Store app can execute `/usr/bin/tailscale`, talk to the `tailscaled` socket, keep a background host alive and autostart at login within Apple's rules was not tested. Given 2.4.5's sandbox/auto-launch/no-root rules and Tailscale's operator/root requirements, Mac App Store is a poor fit for the desktop host. Prefer Developer ID direct distribution and notarization.
- **FACT — direct macOS distribution:** Apple's notarization service checks Developer ID-signed software and issues a ticket that Gatekeeper uses at first launch; Apple documents notarization for apps, disk images and installers. ([Apple notarization](https://developer.apple.com/developer-id))
- **FACT — frameworks:** Tauri, Electron and Flutter all document Mac App Store/macOS signing builds; Tauri also documents direct DMG distribution and requires code signing. ([Tauri distribute](https://v2.tauri.app/distribute/); [Flutter macOS deployment](https://docs.flutter.dev/deployment/macos); [Electron MAS guide](https://www.electronjs.org/docs/latest/tutorial/mac-app-store-submission-guide))

### Android / Google Play

- **FACT — target API:** from 2026-08-31, new apps and app updates must target Android 16 (API level 36) or higher; existing apps must target API 35+ to remain available to new users on newer OS versions. In December 2026 this is already in force. ([Google Play target API](https://support.google.com/googleplay/android-developer/answer/11926878))
- **FACT — App Bundle:** new apps have been required to publish with Android App Bundle (`.aab`) on Google Play since August 2021. ([Android App Bundle](https://developer.android.com/guide/app-bundle))
- **FACT — signing:** Play publishing reuses the upload-key + Play App Signing model; Flutter documents `.aab` or `.apk` signed with an upload key and Play App Signing key; Tauri's Google Play guide requires a Play Console account, code signing and `tauri android build --aab`. ([Flutter Android deployment](https://docs.flutter.dev/deployment/android); [Tauri Google Play](https://v2.tauri.app/distribute/google-play/))
- **FACT — foreground services:** beginning with Android 14 (API 34), each foreground service must declare a type and request the matching permission; `dataSync` covers upload/download/transfer and requires `FOREGROUND_SERVICE_DATA_SYNC`, and apps targeting Android 15+ may not launch a `dataSync` foreground service from `BOOT_COMPLETED`. This matters if mobile clients do background transfers. ([Android foreground service types](https://developer.android.com/develop/background-work/services/fgs/service-types))
- **FACT — cleartext:** target API 28+ defaults to cleartext disabled and API 38+ ignores `usesCleartextTraffic`; a Network Security Configuration exception is the supported path. ([Android application element](https://developer.android.com/guide/topics/manifest/application-element); [Android cleartext communications](https://developer.android.com/privacy-and-security/risks/cleartext-communications))
- **COULD NOT VERIFY:** no Android Play rule equivalent to Apple's "must work without another app" was found in the sources checked; the Android client still depends on the Tailscale app/VPN operationally.

### Windows / Microsoft Store

- **FACT — package types:** Microsoft Store accepts MSIX (recommended) or traditional MSI/EXE. For MSIX/AppX submissions the Store automatically re-signs the package; a CA-trusted certificate is not required for Store submission. For MSI/EXE submissions, the installer and PE files must be signed with a CA-trusted certificate, the download URL must be versioned and immutable, and install must be silent. ([Microsoft Store MSIX requirements](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements); [Microsoft Store MSI/EXE requirements](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/app-package-requirements))
- **FACT — external signing:** Electron's code-signing docs describe signing Windows builds and warn that unsigned apps show Windows warning dialogs; Electron and Tauri both document signing/distribution guides. ([Electron code signing](https://www.electronjs.org/docs/latest/tutorial/code-signing); [Tauri distribute](https://v2.tauri.app/distribute/))
- **FACT — Flutter Windows packaging:** Flutter documents MSIX packaging for Microsoft Store (Store handles signing) or self-distribution (requires a `.pfx` signature). ([Flutter Windows build](https://docs.flutter.dev/platform-integration/windows/building))

### Linux

- **FACT — packaging:** Tauri documents Debian, Snap, AppImage, Flatpak, RPM and AUR distribution; Compose Multiplatform desktop produces `.deb`/`.rpm`; Flutter builds native Linux desktop bundles. There is no single Linux store equivalent to Apple/Google/Microsoft. ([Tauri distribute](https://v2.tauri.app/distribute/); [Compose native distribution](https://www.jetbrains.com/help/kotlin-multiplatform-dev/compose-native-distribution.html); [Flutter desktop](https://docs.flutter.dev/platform-integration/desktop))
- **FACT — Flatpak sandbox conflict:** by default a Flatpak has no access to host files, no network access, and no access to processes outside the sandbox; these require explicit manifest permissions (`--filesystem`, `--share=network`, etc.). A Flatpak-packaged desktop host that must read the user's drive and invoke or talk to host `tailscaled` needs a packaging design and review; distro packages/AppImage are easier for host privileges. ([Flatpak sandbox permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html))

### Update mechanisms by stack

| Stack | Desktop updates | Mobile updates |
| --- | --- | --- |
| **Tauri 2** | First-party `updater` plugin; signatures are required and cannot be disabled; setup is gated to desktop (`#[cfg(desktop)]`, Cargo target `macos/windows/linux`). ([Tauri updater](https://v2.tauri.app/plugin/updater/)) | Apple App Store / Google Play |
| **Electron** | Built-in Squirrel/`autoUpdater`; docs cover macOS and Windows metadata; `update.electronjs.org` is for macOS/Windows, macOS builds code-signed; Linux is not covered by that flow. ([Electron updates](https://www.electronjs.org/docs/latest/tutorial/updates)) | Not applicable (no mobile runtime) |
| **Flutter** | No first-party desktop auto-update mechanism found in the docs checked (**COULD NOT VERIFY**); release builds go through Android/iOS/macOS toolchains and Windows MSIX/package distribution. ([Flutter deployment](https://docs.flutter.dev/deployment)) | App Store / Google Play |
| **.NET MAUI** | Store/MSIX packaging and Windows deployment; no cross-platform in-app updater found in the MAUI docs checked (**COULD NOT VERIFY**). | App Store / Google Play |
| **KMP + Compose** | `jpackage` native packages; JetBrains notes third-party Conveyor for online updates (requires a license for non-open-source). ([Compose native distribution](https://www.jetbrains.com/help/kotlin-multiplatform-dev/compose-native-distribution.html)) | App Store / Google Play |
| **Native** | Platform-specific (Sparkle/etc., MSIX/Store, distro repos) | App Store / Google Play |

---

## 6. How well coding agents can build them

**JUDGEMENT:** no primary benchmark of agent success rates for these frameworks was found. The table is a reasoned assessment based on the languages, toolchains and docs cited above, not a measured fact.

| Stack | Languages / toolchains (FACT) | Agent fit (JUDGEMENT) | Why |
| --- | --- | --- | --- |
| **Tauri 2** | Web frontend (JS/TS/HTML/CSS) + Rust backend; `create-tauri-app`; Xcode/Android Studio for mobile ([Tauri start](https://v2.tauri.app/start/), [prerequisites](https://v2.tauri.app/start/prerequisites/)) | **Good, with Rust caveat** | TS/React frontend is agent-friendly and shared across five platforms; Rust is strongly typed and well documented (Tauri publishes `llms-full.txt`), but two languages, borrow-checker errors, slower compiles and mobile native toolchains raise iteration cost. |
| **Electron** | JavaScript/TypeScript, Node.js, Chromium; Electron Forge/npm ([README](https://github.com/electron/electron/blob/v45.8.2/README.md)) | **Very good (desktop only)** | Largest JS/TS corpus and fast iteration, but cannot satisfy the mobile half of the requirement. |
| **Flutter** | Dart; `flutter create`; platform plugin code in Swift/Kotlin/C++ when needed ([desktop](https://docs.flutter.dev/platform-integration/desktop)) | **Very good** | One language/UI toolkit for all five; strong docs and tooling; agents are productive in Dart/Flutter. Systems integration (daemon, Tailscale CLI/socket, tray plugin gaps) still needs per-platform native code. |
| **React Native** | JavaScript/TypeScript + React; Metro; native modules; Windows/macOS out-of-tree ([out-of-tree](https://reactnative.dev/docs/out-of-tree-platforms)) | **Very good for iOS/Android; weak for Linux desktop** | Agents are strongest in React/TS, but the Linux gap and out-of-tree desktop platforms break the one-codebase goal. |
| **.NET MAUI** | C# + XAML; .NET workloads; platform-specific code ([supported platforms](https://learn.microsoft.com/en-us/dotnet/maui/supported-platforms)) | **Moderate** | C# is well known to agents, but the Linux gap, lack of first-party tray, and heavy Windows/Visual Studio-oriented workflow add glue. |
| **KMP + Compose** | Kotlin + Gradle + Compose; Xcode for iOS; `jpackage` for desktop ([KMP FAQ](https://kotlinlang.org/docs/multiplatform/faq.html), [packaging](https://www.jetbrains.com/help/kotlin-multiplatform-dev/compose-native-distribution.html)) | **Moderate–good** | Kotlin/Compose is productive for Android-experienced agents; multi-module Gradle, iOS/Xcode integration and desktop packaging are more complex and less common than TS or Flutter. |
| **Native** | Swift/SwiftUI, Kotlin/Compose, C#/WinUI 3, GTK/Qt ([toolkits](https://docs.gtk.org/)) | **Good per platform, costly overall** | Agents can work in each language, but five codebases multiply context, review and build work. |

---

## 7. Shortlist and trade-offs

Only **Tauri 2**, **Flutter** and **Kotlin Multiplatform + Compose** meet the five-platform/one-codebase requirement from the sources checked.

| Stack | Strengths for TailCloud | Main risks/trade-offs |
| --- | --- | --- |
| **Tauri 2** | Smallest footprint of the one-codebase options (<600 KB minimal); first-party system tray; sidecar bundles a Rust/Go/Python daemon; Rust backend for Tailscale CLI/Unix socket, local HTTP server and WebDAV; HTTP plugin supports all five platforms; signed desktop updater; official macOS/iOS/App Store and Google Play guides. | Two languages (TS + Rust); mobile plugin/tooling less mature and shell can't spawn on mobile; webview UI raises Apple 4.2 "repackaged website" risk and 4.2.3 Tailscale-dependency risk; Linux tray event/tooltip gaps and WebKitGTK runtime; macOS sandbox/Mac App Store still conflicts with a persistent host; mobile cleartext HTTP needs device verification. |
| **Flutter** | One language and one UI toolkit for all five; strongest mobile UI/UX and store deployment path; desktop is a first-party supported target; third-party tray_manager covers macOS/Windows/Linux; webdav_client supports all five platforms; self-contained desktop bundles avoid system-webview differences. | Larger self-contained binaries; tray is third-party with Linux click limitation; desktop host integration (daemon, Unix socket, Tailscale CLI) needs plugins/native glue; Flutter itself enforces no cleartext HTTP on mobile, requiring platform config for Taildrive; no first-party desktop updater found; macOS App Store sandbox applies. |
| **KMP + Compose** | One language (Kotlin); stable Compose on Android/iOS/desktop; first-party desktop `Tray()`; native performance; good fit if the team is Android/Kotlin-centric; self-contained desktop packages include a trimmed JRE. | JVM desktop footprint; no cross-compilation (build each OS installer on that OS); Gradle/KMP/Xcode complexity; iOS UI uses Compose rather than native UIKit/SwiftUI views; desktop Linux/macOS tray availability varies; smaller desktop ecosystem; third-party updater; same Mac App Store sandbox limits. |

**Rejected for a v1 single-codebase requirement:**

- **Electron** — no iOS/Android runtime; would need a second mobile stack (hybrid) and carries a Chromium+Node footprint of 100+ MB per app.
- **React Native** — no official Linux platform; macOS/Windows are partner out-of-tree projects; shipping five platforms would require a separate desktop stack. Its strength (iOS/Android UI) is available as a hybrid component.
- **.NET MAUI** — no Linux target; no first-party tray found; would need a second Linux UI (Avalonia/GTK) and platform-specific tray code.
- **Native per platform** — best platform fidelity and store fit, but five codebases and five UIs contradict the one-codebase requirement; viable only with dedicated per-platform teams or as a shared-core/native-UI hybrid.
- **Hybrids** — Electron desktop + RN/Flutter mobile, Tauri desktop + Flutter mobile, KMP shared logic + native UIs, or shared Rust/Go core + native/`tsnet`/`libtailscale` embedding. All trade one codebase for risk isolation; keep as fallbacks rather than the v1 default.

---

## 8. Recommendation

**JUDGEMENT — primary recommendation: Tauri 2, with a Rust core kept reusable as a standalone crate.**

Reasons:

1. **The desktop host is the hard, differentiating part**, and Tauri is the strongest one-codebase fit for it: first-party tray, sidecar packaging for a daemon, small binaries, Rust access to subprocesses/Unix sockets and a local loopback HTTP server for Funnel, plus signed desktop updates. ([Tauri tray](https://v2.tauri.app/learn/system-tray/); [sidecar](https://v2.tauri.app/develop/sidecar/); [updater](https://v2.tauri.app/plugin/updater/))
2. **It reaches all five platforms from one frontend + Rust core**; mobile can use the same HTTP plugin/WebDAV client and UI. ([Tauri 2.0](https://v2.tauri.app/blog/tauri-20/); [HTTP plugin](https://v2.tauri.app/plugin/http-client/))
3. **Mobile is client-only**, so Tauri's mobile gaps (no shell/sidecar spawning, folder-picker limitations) matter less; the mobile app needs UI + WebDAV + cleartext exception, not a daemon. ([Taildrive docs](https://tailscale.com/docs/features/taildrive); [Tauri shell](https://v2.tauri.app/plugin/shell/); [Tauri dialog](https://v2.tauri.app/plugin/dialog/))
4. **Keep the core as a standalone Rust library/crate** (Tailscale CLI/LocalAPI wrapper, Taildrive WebDAV client, share/link server, protocol types). That keeps the door open to a Flutter/RN/native shell if Tauri mobile fails store review or device testing, without rewriting the host logic.

**JUDGEMENT — alternative: Flutter**, if the grilling makes mobile UX or a single-language team the top constraint. Flutter is the cleaner mobile-native story and avoids webview-based Apple 4.2 risk, at the cost of larger binaries, a third-party tray, more desktop-native glue and Flutter's enforced mobile cleartext block. Do not start with a hybrid unless a spike shows Tauri mobile cannot pass the Apple/cleartext checks.

**Distribution stance (JUDGEMENT):** ship desktop direct — macOS Developer ID signed + notarized (not Mac App Store first), Windows signed installer/MSIX, Linux distro package/AppImage (not Flatpak-first for the host) — and ship mobile through the App Store and Google Play with a specific cleartext exception for `100.100.100.100`. Verify iOS guideline 4.2/4.2.3 risk early; if Apple rejects a Tailscale-dependent client, options are adding standalone local functionality or embedding a userspace Tailscale node via `tsnet`/`libtailscale` (a separate architecture decision). ([Apple guidelines](https://developer.apple.com/app-store/review/guidelines/); [Apple notarization](https://developer.apple.com/developer-id); [tsnet](https://tailscale.com/docs/features/tsnet); [libtailscale](https://github.com/tailscale/libtailscale))

---

## 9. Verification spikes before an ADR

1. **Mobile Taildrive client spike:** on iOS and Android, from a custom app in the chosen stack, connect to `100.100.100.100:8080` while Tailscale is connected; verify directory listing, upload/download/cancel, large files, and cleartext exception behaviour on the minimum supported iOS/Android versions.
2. **Desktop Tailscale integration spike:** on the reference Omarchy host and on Windows/macOS, configure a Taildrive share and Serve/Funnel on port 10000 via CLI/LocalAPI; confirm operator/root permission path and confirm no `serve reset`/bare `funnel` calls wipe existing 443/8443 config. ([transport facts](tailscale-transport-facts.md))
3. **Background/tray spike:** tray + autostart + background daemon (or sidecar) on Linux/Windows/macOS; test the Linux desktop environment's tray support and click/menu behaviour.
4. **Apple review-risk spike:** decide whether the iOS app can pass 4.2 (webview/minimum functionality) and 4.2.3(i) (working without another app); if not, evaluate adding standalone local features or embedding `tsnet`/`libtailscale`.
5. **macOS distribution spike:** confirm Mac App Store sandbox vs Tailscale CLI/socket/background conflict; plan Developer ID + notarization for direct distribution.
6. **Update/signing spike:** Tauri updater signing keys and CI; Apple/Google/Windows signing credentials; Linux package/Flatpak feasibility for host privileges.

---

## Sources

### Tailscale (product-internal and official)

- [Tailscale Taildrive](https://tailscale.com/docs/features/taildrive)
- [Tailscale tsnet](https://tailscale.com/docs/features/tsnet)
- [Tailscale libtailscale](https://github.com/tailscale/libtailscale)
- [Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve)
- [Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel)
- [Tailscale CLI reference](https://tailscale.com/docs/reference/tailscale-cli)
- [`docs/research/tailscale-transport-facts.md`](tailscale-transport-facts.md) (2026-12-27)

### Tauri 2

- [What is Tauri?](https://v2.tauri.app/start/)
- [Prerequisites](https://v2.tauri.app/start/prerequisites/)
- [Tauri 2.0 Stable Release](https://v2.tauri.app/blog/tauri-20/)
- [Tauri full documentation (llms-full.txt)](https://v2.tauri.app/llms-full.txt)
- [System Tray](https://v2.tauri.app/learn/system-tray/)
- [Embedding External Binaries (sidecar)](https://v2.tauri.app/develop/sidecar/)
- [Distribute](https://v2.tauri.app/distribute/)
- [App Store](https://v2.tauri.app/distribute/app-store/)
- [Google Play](https://v2.tauri.app/distribute/google-play/)
- [macOS Code Signing](https://v2.tauri.app/distribute/sign/macos/)
- [iOS Code Signing](https://v2.tauri.app/distribute/sign/ios/)
- [Plugins / support table](https://v2.tauri.app/plugin/)
- [HTTP Client plugin](https://v2.tauri.app/plugin/http-client/)
- [Shell plugin](https://v2.tauri.app/plugin/shell/)
- [Dialog plugin](https://v2.tauri.app/plugin/dialog/)
- [Updater plugin](https://v2.tauri.app/plugin/updater/)

### Electron

- [Electron README, v45.8.2](https://github.com/electron/electron/blob/v45.8.2/README.md)
- [Tray API](https://www.electronjs.org/docs/latest/api/tray)
- [Updating Applications](https://www.electronjs.org/docs/latest/tutorial/updates)
- [Code Signing](https://www.electronjs.org/docs/latest/tutorial/code-signing)
- [Mac App Store Submission Guide](https://www.electronjs.org/docs/latest/tutorial/mac-app-store-submission-guide)
- [Electron releases API (v45.8.2)](https://api.github.com/repos/electron/electron/releases/latest)

### Flutter

- [Supported deployment platforms](https://docs.flutter.dev/reference/supported-platforms)
- [Desktop support for Flutter](https://docs.flutter.dev/platform-integration/desktop)
- [Build and release a macOS app](https://docs.flutter.dev/deployment/macos)
- [Build and release an Android app](https://docs.flutter.dev/deployment/android)
- [Build and release an iOS app](https://docs.flutter.dev/deployment/ios)
- [Deployment overview](https://docs.flutter.dev/deployment)
- [Measuring your app's size](https://docs.flutter.dev/perf/app-size)
- [Insecure HTTP connections are disabled by default on iOS and Android](https://docs.flutter.dev/release/breaking-changes/network-policy-ios-android)
- [Building Windows apps with Flutter](https://docs.flutter.dev/platform-integration/windows/building)
- [tray_manager (pub.dev)](https://pub.dev/packages/tray_manager)
- [webdav_client (pub.dev)](https://pub.dev/packages/webdav_client)

### .NET MAUI

- [Supported platforms for .NET MAUI apps](https://learn.microsoft.com/en-us/dotnet/maui/supported-platforms)
- [Runtimes and compilation in .NET MAUI](https://learn.microsoft.com/en-us/dotnet/maui/deployment/runtimes-compilation?view=net-maui-11.0)
- [.NET Process class](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.process?view=net-11.0)
- [.NET HttpClient class](https://learn.microsoft.com/en-us/dotnet/api/system.net.http.httpclient?view=net-11.0)

### Kotlin Multiplatform / Compose Multiplatform

- [Stability of supported platforms](https://kotlinlang.org/docs/multiplatform/supported-platforms.html)
- [KMP FAQ](https://kotlinlang.org/docs/multiplatform/faq.html)
- [Tray and notifications (Compose desktop)](https://kotlinlang.org/docs/multiplatform/compose-desktop-tray.html)
- [Compose native distributions](https://www.jetbrains.com/help/kotlin-multiplatform-dev/compose-native-distribution.html)
- [Ktor client requests](https://ktor.io/docs/client-requests.html)
- [Java ProcessBuilder](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/lang/ProcessBuilder.html)

### React Native

- [React Native](https://reactnative.dev/)
- [Out-of-Tree Platforms](https://reactnative.dev/docs/out-of-tree-platforms)
- [React Native Windows](https://github.com/microsoft/react-native-windows)
- [React Native macOS](https://github.com/microsoft/react-native-macos)

### Platform, store and security rules

- [Apple App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/) (accessed 2026-12-28; sections 2.4.5, 2.5.2, 2.5.4, 4.2, 4.2.3)
- [Apple: Notarizing macOS software before distribution](https://developer.apple.com/developer-id)
- [Apple: Preventing Insecure Network Connections](https://developer.apple.com/documentation/security/preventing-insecure-network-connections)
- [Apple: NSExceptionDomains](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity/nsexceptiondomains)
- [Apple: About the background execution sequence](https://developer.apple.com/documentation/uikit/about-the-background-execution-sequence)
- [Google Play: Target API level requirements](https://support.google.com/googleplay/android-developer/answer/11926878)
- [Android: `<application>` element / usesCleartextTraffic](https://developer.android.com/guide/topics/manifest/application-element)
- [Android: Cleartext communications](https://developer.android.com/privacy-and-security/risks/cleartext-communications)
- [Android: Network security configuration](https://developer.android.com/privacy-and-security/security-config)
- [Android: Foreground service types](https://developer.android.com/develop/background-work/services/fgs/service-types)
- [Android: About Android App Bundles](https://developer.android.com/guide/app-bundle)
- [Microsoft Store: App package requirements for MSIX](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements)
- [Microsoft Store: App package requirements for MSI/EXE](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/app-package-requirements)
- [Flatpak: Sandbox permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html)
- [Node.js: Child process](https://nodejs.org/api/child_process.html)
- [Dart: Process class](https://api.dart.dev/dart-io/Process-class.html)
- [Apple: URLSession](https://developer.apple.com/documentation/foundation/urlsession)
- [npm: webdav](https://www.npmjs.com/package/webdav)

### Native toolkits

- [Apple SwiftUI](https://developer.apple.com/documentation/swiftui)
- [Android Jetpack Compose](https://developer.android.com/develop/ui/compose)
- [Microsoft WinUI 3](https://learn.microsoft.com/en-us/windows/apps/winui/winui3/)
- [GTK documentation](https://docs.gtk.org/)
