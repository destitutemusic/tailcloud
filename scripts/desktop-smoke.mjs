// Desktop smoke test: launches the debug app twice with a fake Tailscale CLI.
// 1. Clean launch asserts the Welcome screen.
// 2. Seeded store launch asserts Home with a Shared Folder.
//
// Needs a display: run under `xvfb-run -a` on Linux CI, or a Wayland/X11
// session (locally, a headless Sway display works). The debug binary must be
// built first (see README / CI).

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const binary =
  process.env.TAILCLOUD_SMOKE_BIN ??
  path.join(
    process.env.CARGO_TARGET_DIR ?? path.join(repoRoot, "target"),
    "debug",
    "tailcloud",
  );
if (!fs.existsSync(binary)) {
  console.error(`smoke: app binary not found at ${binary}. Build it with: pnpm --filter @tailcloud/app tauri build --debug --no-bundle`);
  process.exit(1);
}

const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "tailcloud-smoke-"));
const fakeTailscale = path.join(tempRoot, "fake-tailscale");
fs.writeFileSync(
  fakeTailscale,
  `#!${process.execPath}
const args = process.argv.slice(2).join(" ");
if (args === "status --json") {
  process.stdout.write(JSON.stringify({
    Version: "1.104.7",
    BackendState: "Running",
    CurrentTailnet: { Name: "example.com" },
    Self: {
      DNSName: "smoke-host.example.com.",
      TailscaleIPs: ["100.64.0.1"],
      CapMap: { "drive:share": null, "drive:access": null }
    }
  }));
} else if (args === "drive list") {
  process.stdout.write("name    path    as\\n----    ----    --\\n");
} else if (args.startsWith("whois --json")) {
  process.stdout.write(JSON.stringify({
    UserProfile: { LoginName: "smoke@example.com", DisplayName: "Smoke" }
  }));
} else if (args.startsWith("drive share") || args.startsWith("drive unshare")) {
  // success
} else {
  process.stderr.write("unexpected tailscale args: " + args + "\\n");
  process.exit(1);
}
`,
  { mode: 0o755 },
);

function smokeEnv(dataDir, outFile, expect) {
  return {
    ...process.env,
    TAILCLOUD_DATA_DIR: dataDir,
    TAILCLOUD_DISABLE_AUTOSTART: "1",
    TAILCLOUD_TAILSCALE_BIN: fakeTailscale,
    TAILCLOUD_SMOKE_OUT: outFile,
    TAILCLOUD_SMOKE_EXPECT: expect,
    WEBKIT_DISABLE_COMPOSITING_MODE: "1",
    WEBKIT_DISABLE_DMABUF_RENDERER: "1",
    LIBGL_ALWAYS_SOFTWARE: "1",
  };
}

function runApp({ name, dataDir, expect, required, forbidden = [] }) {
  const outFile = path.join(tempRoot, `${name}.json`);
  const result = spawnSync(binary, [], {
    env: smokeEnv(dataDir, outFile, expect),
    encoding: "utf8",
    timeout: 60_000,
  });
  if (result.error) {
    throw new Error(`${name}: could not launch app: ${result.error.message}`);
  }
  if (result.status !== 0) {
    const output = fs.existsSync(outFile) ? fs.readFileSync(outFile, "utf8") : "(no smoke report)";
    throw new Error(
      `${name}: app exited ${result.status}\nstdout: ${result.stdout}\nstderr: ${result.stderr}\nreport: ${output}`,
    );
  }
  const report = JSON.parse(fs.readFileSync(outFile, "utf8"));
  if (!report.ok) {
    throw new Error(`${name}: report not ok: ${JSON.stringify(report)}`);
  }
  for (const text of required) {
    if (!report.text.includes(text)) {
      throw new Error(`${name}: expected text ${JSON.stringify(text)}.\nRendered text:\n${report.text}`);
    }
  }
  for (const text of forbidden) {
    if (report.text.includes(text)) {
      throw new Error(`${name}: unexpected text ${JSON.stringify(text)}.\nRendered text:\n${report.text}`);
    }
  }
  console.log(`smoke: ${name} passed (${required.length} assertions)`);
}

try {
  // 1. Clean launch: Welcome.
  const cleanDir = path.join(tempRoot, "clean-data");
  runApp({
    name: "clean-launch",
    dataDir: cleanDir,
    expect: "Your folders, on your other devices.",
    required: [
      "TAILCLOUD · FIRST RUN",
      "Your folders, on your other devices.",
      "TailCloud shares folders on this computer with your Tailnet, and lets you send files to people outside it with a link.",
      "Get started",
      "Requires Tailscale. No accounts, no telemetry, nothing uploaded to us.",
    ],
    forbidden: ["Shared folders"],
  });

  // 2. Seeded launch: Home with one Shared Folder.
  const seededDir = path.join(tempRoot, "seeded-data");
  fs.mkdirSync(seededDir, { recursive: true });
  const dbPath = path.join(seededDir, "tailcloud.sqlite3");
  const seed = spawnSync(
    "cargo",
    ["run", "-q", "-p", "tailcloud-core", "--example", "seed_fixture", "--", dbPath],
    { cwd: repoRoot, encoding: "utf8", env: process.env, timeout: 120_000 },
  );
  if (seed.error || seed.status !== 0) {
    throw new Error(`seeding Home store failed: ${seed.error?.message ?? ""}\n${seed.stderr}`);
  }
  runApp({
    name: "seeded-home",
    dataDir: seededDir,
    expect: "Taildrive: documents",
    required: [
      "Home",
      "Shared folders",
      "Documents",
      "/home/user/Documents",
      "Taildrive: documents",
      "Shared",
      "No Share Links yet",
      "Remove",
      "No other TailCloud Devices found",
      "Tailscale connected",
    ],
    forbidden: ["No Shared Folders yet"],
  });
} catch (error) {
  console.error(`smoke: FAILED — ${error.message}`);
  console.error(`smoke: artifacts kept in ${tempRoot}`);
  process.exit(1);
}

fs.rmSync(tempRoot, { recursive: true, force: true });
console.log("smoke: all desktop smoke checks passed");
