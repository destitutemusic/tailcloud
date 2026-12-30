// Desktop smoke tests: launches the debug app with a fake Tailscale CLI.
// 1. Clean launch asserts the Welcome screen.
// 2. Seeded store launch asserts Home with a Shared Folder.
// 3. Seeded store + local hello responder + fake Tailscale peer asserts discovery.
// 4. Seeded store + occupied port 47800 asserts the blocking port-busy screen.
//
// Needs a display: run under `xvfb-run -a` on Linux CI, or a Wayland/X11
// session (locally, a headless Sway display works). The debug binary must be
// built first (see README / CI).

import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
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
  const selfIp = process.env.SMOKE_SELF_IP || "127.0.0.1";
  const users = process.env.SMOKE_USERS_JSON
    ? JSON.parse(process.env.SMOKE_USERS_JSON)
    : { "1": { ID: 1, LoginName: "smoke@example.com", DisplayName: "Smoke" } };
  const peers = process.env.SMOKE_PEERS_JSON
    ? JSON.parse(process.env.SMOKE_PEERS_JSON)
    : {};
  process.stdout.write(JSON.stringify({
    Version: "1.104.7",
    BackendState: "Running",
    CurrentTailnet: { Name: "example.com", MagicDNSSuffix: "smoke.ts.net" },
    Self: {
      ID: "n-host-smoke",
      HostName: "smoke-host",
      DNSName: "smoke-host.smoke.ts.net.",
      TailscaleIPs: [selfIp],
      UserID: 1,
      CapMap: { "drive:share": null, "drive:access": null }
    },
    User: users,
    Peer: peers
  }));
} else if (args === "drive list") {
  const header = "name".padEnd(12) + "path".padEnd(28) + "as";
  const row = "documents".padEnd(12) + "/home/user/Documents".padEnd(28) + "smoke@example.com";
  process.stdout.write(header + "\\n" + row + "\\n");
} else if (args.startsWith("whois --json")) {
  process.stdout.write(JSON.stringify({
    Node: { ID: 1, StableID: "n-smoke-caller", User: 1, Tags: null },
    UserProfile: { ID: 1, LoginName: "smoke@example.com", DisplayName: "Smoke" }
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

function smokeEnv(dataDir, outFile, expect, extraEnv = {}) {
  return {
    ...process.env,
    TAILCLOUD_DATA_DIR: dataDir,
    TAILCLOUD_DISABLE_AUTOSTART: "1",
    TAILCLOUD_DISABLE_UPDATE_CHECK: "1",
    TAILCLOUD_TAILSCALE_BIN: fakeTailscale,
    TAILCLOUD_TAILSCALE_SOCKET: path.join(tempRoot, "no-tailscale.sock"),
    TAILCLOUD_SMOKE_OUT: outFile,
    TAILCLOUD_SMOKE_EXPECT: expect,
    WEBKIT_DISABLE_COMPOSITING_MODE: "1",
    WEBKIT_DISABLE_DMABUF_RENDERER: "1",
    LIBGL_ALWAYS_SOFTWARE: "1",
    ...extraEnv,
  };
}

function launchApp({ name, dataDir, expect, extraEnv = {} }) {
  const outFile = path.join(tempRoot, `${name}.json`);
  return new Promise((resolve, reject) => {
    const child = spawn(binary, [], {
      env: smokeEnv(dataDir, outFile, expect, extraEnv),
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => {
      stdout += chunk;
    });
    child.stderr.on("data", (chunk) => {
      stderr += chunk;
    });
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
      reject(new Error(`${name}: timed out waiting for the app`));
    }, 60_000);
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(new Error(`${name}: could not launch app: ${error.message}`));
    });
    child.on("exit", (code, signal) => {
      clearTimeout(timer);
      resolve({ code, signal, stdout, stderr, outFile });
    });
  });
}

async function runApp({ name, dataDir, expect, extraEnv, required, forbidden = [] }) {
  const result = await launchApp({ name, dataDir, expect, extraEnv });
  if (result.code !== 0) {
    const output = fs.existsSync(result.outFile)
      ? fs.readFileSync(result.outFile, "utf8")
      : "(no smoke report)";
    throw new Error(
      `${name}: app exited ${result.code} (signal ${result.signal})\nstdout: ${result.stdout}\nstderr: ${result.stderr}\nreport: ${output}`,
    );
  }
  const report = JSON.parse(fs.readFileSync(result.outFile, "utf8"));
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

function seedStore(dataDir) {
  fs.mkdirSync(dataDir, { recursive: true });
  const dbPath = path.join(dataDir, "tailcloud.sqlite3");
  const seed = spawnSync(
    "cargo",
    ["run", "-q", "-p", "tailcloud-core", "--example", "seed_fixture", "--", dbPath],
    { cwd: repoRoot, encoding: "utf8", env: process.env, timeout: 120_000 },
  );
  if (seed.error || seed.status !== 0) {
    throw new Error(`seeding Home store failed: ${seed.error?.message ?? ""}\n${seed.stderr}`);
  }
}

function occupyPort(port) {
  return new Promise((resolve, reject) => {
    const server = net.createServer((socket) => socket.destroy());
    server.once("error", reject);
    server.listen(port, "127.0.0.1", () => resolve(server));
  });
}

function closeServer(server) {
  return new Promise((resolve) => server.close(() => resolve()));
}

try {
  // 1. Clean launch: Welcome.
  const cleanDir = path.join(tempRoot, "clean-data");
  await runApp({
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

  // 2. Seeded launch: Home with one Shared Folder (also starts 47800).
  const seededDir = path.join(tempRoot, "seeded-data");
  seedStore(seededDir);
  await runApp({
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

  // 3. Discovery: fake Tailscale peer + local hello responder on loopback.
  const discoveryDir = path.join(tempRoot, "discovery-data");
  seedStore(discoveryDir);
  const hello = {
    appId: "app.tailcloud",
    protocolVersion: 1,
    role: "host",
    displayName: "Peer Smoke",
    nodeId: "n-peer-smoke",
    magicDnsName: "peer-smoke.smoke.ts.net",
  };
  const responder = http.createServer((request, response) => {
    if (request.method === "GET" && request.url === "/tailcloud/v1/hello") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify(hello));
    } else {
      response.writeHead(404);
      response.end();
    }
  });
  await new Promise((resolve) => responder.listen(0, "127.0.0.1", resolve));
  const responderPort = responder.address().port;
  try {
    await runApp({
      name: "discovery-home",
      dataDir: discoveryDir,
      expect: "Peer Smoke",
      extraEnv: {
        TAILCLOUD_DISCOVERY_ENDPOINTS: `peer-smoke.smoke.ts.net=127.0.0.1:${responderPort}`,
        SMOKE_PEERS_JSON: JSON.stringify({
          "peer-key": {
            ID: "n-peer-smoke",
            HostName: "peer-smoke",
            DNSName: "peer-smoke.smoke.ts.net.",
            TailscaleIPs: ["127.0.0.1"],
            Online: true,
            LastSeen: "2026-12-28T11:10:00.1Z",
            UserID: 1,
          },
        }),
      },
      required: [
        "Home",
        "Other hosts",
        "Peer Smoke",
        "discovered automatically",
        "Taildrive: documents",
      ],
      forbidden: ["No other TailCloud Devices found"],
    });
  } finally {
    await closeServer(responder);
  }

  // 4. Port 47800 busy blocking screen.
  const busyDir = path.join(tempRoot, "busy-data");
  seedStore(busyDir);
  const blocker = await occupyPort(47800);
  try {
    await runApp({
      name: "port-busy",
      dataDir: busyDir,
      expect: "Port 47800 is in use",
      required: [
        "TAILCLOUD · STARTUP ERROR",
        "Port 47800 is in use",
        "TailCloud needs port 47800 on your Tailscale address so other Devices can find this Host. Another program is using it; TailCloud will not switch ports. Free the port and try again.",
        'ACLs or a host firewall blocking 47800 show as "No hosts found" on Clients instead.',
      ],
      forbidden: ["Shared folders"],
    });
  } finally {
    await closeServer(blocker);
  }
} catch (error) {
  console.error(`smoke: FAILED — ${error.message}`);
  console.error(`smoke: artifacts kept in ${tempRoot}`);
  process.exit(1);
}

fs.rmSync(tempRoot, { recursive: true, force: true });
console.log("smoke: all desktop smoke checks passed");
