#!/usr/bin/env node
// Release artifact helpers for TailCloud.
//
// Subcommands:
//   collect  --platform windows|macos|linux --bundle-dir <dir> --out <dir>
//   checksums --assets <dir> --out <dir>
//   build    --version <semver> --tag <v...> --assets <dir> --out <dir>
//            [--notes <text>] [--notes-file <file>]
//   verify   --manifest <latest.json> --assets <dir>
//            [--config <tauri.conf.json>] [--pubkey <base64>]
//
// No third-party npm packages are required. The updater manifest signature
// verification mirrors Tauri's minisign check (Ed25519/Blake2b-512 with the
// signed version in the trusted comment).

import {
  createHash,
  createPublicKey,
  verify as verifySignature,
} from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const REPO_RELEASES_PREFIX =
  "https://github.com/destitutemusic/tailcloud/releases/download/";
const DEFAULT_TAURI_CONFIG = "apps/tailcloud/src-tauri/tauri.conf.json";

// Product artifact names emitted by Tauri for TailCloud. `collect`,
// `checksums` and `build` only accept files matching these patterns, so
// bundler helpers such as linuxdeploy-*.AppImage are never shipped or picked
// up by the updater manifest.
const WINDOWS_PRODUCT = /^TailCloud_.*-setup\.exe(?:\.sig)?$/;
const MACOS_PRODUCT =
  /^TailCloud(?:_.*)?(?:\.dmg|\.app\.tar\.gz(?:\.sig)?)$/;
const LINUX_PRODUCT = /^TailCloud_.+\.(?:AppImage(?:\.sig)?|deb(?:\.sig)?)$/;
const ANDROID_PRODUCT = /^TailCloud_.+\.apk$/;
const IOS_SIMULATOR_PRODUCT = /^TailCloud-ios-simulator\.zip$/;

function isProductArtifact(name) {
  return (
    WINDOWS_PRODUCT.test(name) ||
    MACOS_PRODUCT.test(name) ||
    LINUX_PRODUCT.test(name) ||
    ANDROID_PRODUCT.test(name) ||
    IOS_SIMULATOR_PRODUCT.test(name)
  );
}

function fail(message) {
  console.error(`release-manifest: ${message}`);
  process.exit(1);
}

function parseArgs(argv) {
  const [command, ...rest] = argv;
  const options = {};
  for (let index = 0; index < rest.length; index += 1) {
    const part = rest[index];
    if (!part.startsWith("--")) {
      fail(`unexpected argument: ${part}`);
    }
    const key = part.slice(2);
    const value = rest[index + 1];
    if (value === undefined || value.startsWith("--")) {
      options[key] = true;
    } else {
      options[key] = value;
      index += 1;
    }
  }
  return { command, options };
}

function required(options, key) {
  const value = options[key];
  if (typeof value !== "string" || value.length === 0) {
    fail(`missing --${key}`);
  }
  return value;
}

function walkFiles(root) {
  const results = [];
  const stack = [root];
  while (stack.length > 0) {
    const current = stack.pop();
    const entries = fs.readdirSync(current, { withFileTypes: true });
    for (const entry of entries) {
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) {
        stack.push(full);
      } else if (entry.isFile()) {
        results.push(full);
      }
    }
  }
  return results.sort();
}

function normalizePath(filePath) {
  return filePath.split(path.sep).join("/");
}

function copyAssets(assetsDir, outDir) {
  if (!fs.existsSync(assetsDir) || !fs.statSync(assetsDir).isDirectory()) {
    fail(`assets directory not found: ${assetsDir}`);
  }
  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(outDir, { recursive: true });
  const copies = new Map();
  for (const source of walkFiles(assetsDir)) {
    const name = path.basename(source);
    if (name === ".DS_Store" || name === "SHA256SUMS.txt" || name === "latest.json") {
      continue;
    }
    if (!isProductArtifact(name)) {
      continue;
    }
    if (copies.has(name)) {
      fail(`duplicate asset filename: ${name}`);
    }
    copies.set(name, source);
    fs.copyFileSync(source, path.join(outDir, name));
  }
  return [...copies.keys()].sort();
}

function sha256File(filePath) {
  return createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
}

function writeChecksums(outDir) {
  const names = fs
    .readdirSync(outDir)
    .filter((name) => name !== "SHA256SUMS.txt" && fs.statSync(path.join(outDir, name)).isFile())
    .sort();
  const lines = names.map(
    (name) => `${sha256File(path.join(outDir, name))}  ${name}`,
  );
  fs.writeFileSync(path.join(outDir, "SHA256SUMS.txt"), `${lines.join("\n")}\n`);
  return names.length;
}

function commandCollect(options) {
  const platform = required(options, "platform");
  const bundleDir = required(options, "bundle-dir");
  const outDir = required(options, "out");
  if (!fs.existsSync(bundleDir)) {
    fail(`bundle dir not found: ${bundleDir}`);
  }
  fs.mkdirSync(outDir, { recursive: true });
  const matchers = {
    windows: (normalized) =>
      normalized.includes("/bundle/nsis/") &&
      WINDOWS_PRODUCT.test(path.posix.basename(normalized)),
    macos: (normalized) =>
      normalized.includes("/bundle/") &&
      MACOS_PRODUCT.test(path.posix.basename(normalized)),
    linux: (normalized) =>
      normalized.includes("/bundle/") &&
      LINUX_PRODUCT.test(path.posix.basename(normalized)),
  };
  const matcher = matchers[platform];
  if (!matcher) {
    fail(`unknown platform: ${platform}`);
  }
  let copied = 0;
  for (const source of walkFiles(bundleDir)) {
    const normalized = normalizePath(source);
    if (!matcher(normalized)) {
      continue;
    }
    const name = path.basename(source);
    fs.copyFileSync(source, path.join(outDir, name));
    const size = fs.statSync(source).size;
    console.log(`collected ${name} (${size} bytes)`);
    copied += 1;
  }
  if (copied === 0) {
    fail(`no ${platform} bundle artifacts found under ${bundleDir}`);
  }
}

function commandChecksums(options) {
  const assetsDir = required(options, "assets");
  const outDir = required(options, "out");
  const assets = copyAssets(assetsDir, outDir);
  if (assets.length === 0) {
    fail(`no TailCloud release artifacts found in ${assetsDir}`);
  }
  const count = writeChecksums(outDir);
  console.log(`wrote SHA256SUMS.txt for ${count} files`);
}

function decodeMinisignPublicKey(pubkeyBase64) {
  let text;
  try {
    text = Buffer.from(pubkeyBase64, "base64").toString("utf8");
  } catch {
    fail("updater public key is not valid base64");
  }
  const lines = text.trim().split("\n");
  if (lines.length < 2) {
    fail("updater public key has an unexpected format");
  }
  const raw = Buffer.from(lines[1], "base64");
  if (raw.length !== 42) {
    fail("updater public key has an unexpected length");
  }
  const algorithm = raw.subarray(0, 2).toString("latin1");
  if (algorithm !== "Ed" && algorithm !== "ED") {
    fail(`unsupported updater public key algorithm: ${algorithm}`);
  }
  return {
    keyId: raw.subarray(2, 10),
    rawPublicKey: raw.subarray(10, 42),
  };
}

function decodeMinisignSignature(signatureBase64) {
  let text;
  try {
    text = Buffer.from(signatureBase64, "base64").toString("utf8");
  } catch {
    fail("update signature is not valid base64");
  }
  const lines = text.trim().split("\n");
  if (lines.length < 4) {
    fail("update signature has an unexpected format");
  }
  const first = Buffer.from(lines[1], "base64");
  if (first.length !== 74) {
    fail("update signature has an unexpected length");
  }
  const algorithm = first.subarray(0, 2).toString("latin1");
  if (algorithm !== "Ed" && algorithm !== "ED") {
    fail(`unsupported update signature algorithm: ${algorithm}`);
  }
  if (!lines[2].startsWith("trusted comment: ")) {
    fail("update signature has no trusted comment");
  }
  const trustedComment = lines[2].slice("trusted comment: ".length);
  const globalSignature = Buffer.from(lines[3], "base64");
  if (globalSignature.length !== 64) {
    fail("update signature has an invalid global signature");
  }
  return {
    keyId: first.subarray(2, 10),
    signature: first.subarray(10, 74),
    prehashed: algorithm === "ED",
    trustedComment,
    globalSignature,
  };
}

function normalizedVersion(value) {
  return value.trim().replace(/^v/, "");
}

function verifyMinisign(data, signatureBase64, pubkeyBase64, expectedVersion) {
  const pubkey = decodeMinisignPublicKey(pubkeyBase64);
  const signature = decodeMinisignSignature(signatureBase64);
  if (!pubkey.keyId.equals(signature.keyId)) {
    fail("update signature key id does not match the embedded public key");
  }
  const keyObject = createPublicKey({
    key: Buffer.concat([
      Buffer.from("302a300506032b6570032100", "hex"),
      pubkey.rawPublicKey,
    ]),
    format: "der",
    type: "spki",
  });
  const message = signature.prehashed
    ? createHash("blake2b512").update(data).digest()
    : data;
  if (!verifySignature(null, message, keyObject, signature.signature)) {
    fail("update artifact signature is invalid");
  }
  const globalMessage = Buffer.concat([
    signature.signature,
    Buffer.from(signature.trustedComment, "utf8"),
  ]);
  if (
    !verifySignature(
      null,
      globalMessage,
      keyObject,
      signature.globalSignature,
    )
  ) {
    fail("update signature trusted comment signature is invalid");
  }
  const versionField = signature.trustedComment
    .split("\t")
    .find((field) => field.startsWith("version:"))
    ?.slice("version:".length);
  if (!versionField) {
    fail("update signature does not include a signed app version");
  }
  if (normalizedVersion(versionField) !== normalizedVersion(expectedVersion)) {
    fail(
      `update artifact is signed for version ${versionField}, not ${expectedVersion}`,
    );
  }
}

function findSingle(files, pattern, outDir, label) {
  const matches = files.filter((name) => pattern.test(name) && !name.endsWith(".sig"));
  if (matches.length !== 1) {
    fail(
      matches.length === 0
        ? `missing ${label} artifact (expected a signed updater bundle)`
        : `expected a single ${label} artifact, found: ${matches.join(", ")}`,
    );
  }
  const name = matches[0];
  const sigName = `${name}.sig`;
  if (!files.includes(sigName)) {
    fail(`missing updater signature ${sigName} for ${label}`);
  }
  const signature = fs.readFileSync(path.join(outDir, sigName), "utf8").trim();
  if (!signature) {
    fail(`updater signature ${sigName} is empty`);
  }
  return { name, signature };
}

function commandBuild(options) {
  const version = required(options, "version");
  const tag = required(options, "tag");
  const assetsDir = required(options, "assets");
  const outDir = required(options, "out");
  if (tag !== `v${version}`) {
    fail(`tag ${tag} does not match version ${version} (expected v${version})`);
  }
  let notes = typeof options.notes === "string" ? options.notes : "";
  let notesFile = null;
  if (typeof options["notes-file"] === "string") {
    notesFile = required(options, "notes-file");
    notes = fs.readFileSync(notesFile, "utf8").trim();
  }
  if (!notes) {
    notes = `TailCloud ${tag}`;
  }
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) {
    fail(`version is not SemVer: ${version}`);
  }
  const files = copyAssets(assetsDir, outDir);
  const windows = findSingle(
    files,
    /^TailCloud_[^/]*-setup\.exe$/,
    outDir,
    "Windows NSIS",
  );
  const macos = findSingle(
    files,
    /^TailCloud(?:_.*)?\.app\.tar\.gz$/,
    outDir,
    "macOS updater",
  );
  const linux = findSingle(files, /^TailCloud_.+\.AppImage$/, outDir, "Linux AppImage");
  const urlBase = `${REPO_RELEASES_PREFIX}v${version}`;
  const entry = (artifact) => ({
    signature: artifact.signature,
    url: `${urlBase}/${encodeURIComponent(artifact.name)}`,
  });
  const manifest = {
    version,
    notes,
    pub_date: new Date().toISOString(),
    platforms: {
      "darwin-aarch64": entry(macos),
      "darwin-x86_64": entry(macos),
      "linux-x86_64": entry(linux),
      "windows-x86_64": entry(windows),
    },
  };
  fs.writeFileSync(
    path.join(outDir, "latest.json"),
    `${JSON.stringify(manifest, null, 2)}\n`,
  );
  const count = writeChecksums(outDir);
  console.log(
    `wrote latest.json and SHA256SUMS.txt for ${count} files (${files.length} input files)`,
  );
}

function commandVerify(options) {
  const manifestPath = required(options, "manifest");
  const assetsDir = required(options, "assets");
  let pubkey = typeof options.pubkey === "string" ? options.pubkey : null;
  if (!pubkey) {
    const configPath =
      typeof options.config === "string"
        ? options.config
        : DEFAULT_TAURI_CONFIG;
    const config = JSON.parse(fs.readFileSync(configPath, "utf8"));
    pubkey = config?.plugins?.updater?.pubkey;
  }
  if (typeof pubkey !== "string" || pubkey.length === 0) {
    fail("no updater public key configured");
  }
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  const version = manifest.version;
  if (typeof version !== "string" || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) {
    fail("manifest version is missing or not SemVer");
  }
  const platforms = manifest.platforms;
  if (!platforms || typeof platforms !== "object") {
    fail("manifest platforms object is missing");
  }
  const expectedPrefix = `${REPO_RELEASES_PREFIX}v${version}/`;
  let verified = 0;
  for (const [target, entry] of Object.entries(platforms)) {
    if (!entry || typeof entry.url !== "string" || typeof entry.signature !== "string") {
      fail(`manifest platform ${target} is missing url/signature`);
    }
    if (!entry.url.startsWith(expectedPrefix)) {
      fail(`manifest platform ${target} URL is not under ${expectedPrefix}`);
    }
    const filename = decodeURIComponent(new URL(entry.url).pathname.split("/").pop());
    const artifactPath = path.join(assetsDir, filename);
    if (!fs.existsSync(artifactPath)) {
      fail(`manifest platform ${target} artifact not found: ${artifactPath}`);
    }
    verifyMinisign(
      fs.readFileSync(artifactPath),
      entry.signature,
      pubkey,
      version,
    );
    console.log(`verified ${target} -> ${filename}`);
    verified += 1;
  }
  if (verified === 0) {
    fail("manifest has no platforms to verify");
  }
  const checksumsPath = path.join(assetsDir, "SHA256SUMS.txt");
  if (fs.existsSync(checksumsPath)) {
    const lines = fs
      .readFileSync(checksumsPath, "utf8")
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
    for (const line of lines) {
      const match = /^([0-9a-f]{64})  (.+)$/.exec(line);
      if (!match) {
        fail(`malformed checksum line: ${line}`);
      }
      const filePath = path.join(assetsDir, match[2]);
      if (!fs.existsSync(filePath)) {
        fail(`checksum entry missing file: ${match[2]}`);
      }
      const actual = sha256File(filePath);
      if (actual !== match[1]) {
        fail(`checksum mismatch for ${match[2]}`);
      }
    }
    console.log(`verified SHA256SUMS.txt (${lines.length} files)`);
  }
  console.log(`manifest ${manifestPath} is valid for ${verified} platform entries`);
}

const { command, options } = parseArgs(process.argv.slice(2));
switch (command) {
  case "collect":
    commandCollect(options);
    break;
  case "checksums":
    commandChecksums(options);
    break;
  case "build":
    commandBuild(options);
    break;
  case "verify":
    commandVerify(options);
    break;
  default:
    fail(`unknown command: ${command ?? "(none)"}`);
}
