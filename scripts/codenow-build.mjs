#!/usr/bin/env node
// Build a CodeNow client for one site.
//
//   node scripts/codenow-build.mjs --site myrelay --console https://console.example.com \
//        [--pubkey <ed25519 base64>] [--name "某某 Codex"] \
//        [--updater-pubkey <minisign pubkey> --updater-endpoint <url>] \
//        [--dry-run] [-- <extra args for `tauri build`>]
//
// What it does:
//   1. Reads the config signing public key (from --pubkey, else the console's
//      /api/public/pubkey) and checks the site's published config against it.
//   2. Writes a Tauri config override (productName, identifier com.codenow.<site>,
//      deep-link scheme codenow-<site>, updater settings) to
//      src-tauri/target/codenow/<site>.tauri.json.
//   3. Runs `pnpm tauri build --config <override>` with CODENOW_* set, which
//      src-tauri/build.rs and src-tauri/src/codenow/mod.rs read at compile time.
//
// It never creates or stores private keys. Updater artifacts are only produced
// when the operator passes their own updater public key and has
// TAURI_SIGNING_PRIVATE_KEY in the environment; otherwise auto-update is
// switched off for the build, so clients never trust upstream's key.

import { spawnSync } from "node:child_process";
import { createPublicKey, verify } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

function parseArgs(argv) {
  const out = { extra: [] };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--") {
      out.extra = argv.slice(i + 1);
      break;
    }
    if (a === "--dry-run") {
      out.dryRun = true;
      continue;
    }
    if (a === "-h" || a === "--help") {
      out.help = true;
      continue;
    }
    const m = /^--([a-z-]+)(?:=(.*))?$/.exec(a);
    if (!m) fail(`unknown argument: ${a}`);
    const value = m[2] ?? argv[++i];
    if (value === undefined) fail(`--${m[1]} needs a value`);
    out[m[1]] = value;
  }
  return out;
}

function fail(message) {
  console.error(`codenow-build: ${message}`);
  process.exit(1);
}

const SITE_ID = /^[a-z0-9][a-z0-9-]{0,31}$/;

// Raw 32-byte Ed25519 key (base64) -> KeyObject.
function ed25519Key(b64) {
  const raw = Buffer.from(b64.trim(), "base64");
  if (raw.length !== 32) fail("config public key must be 32 bytes (base64)");
  const spki = Buffer.concat([
    Buffer.from("302a300506032b6570032100", "hex"),
    raw,
  ]);
  return createPublicKey({ key: spki, format: "der", type: "spki" });
}

async function getJSON(url) {
  const res = await fetch(url, { headers: { accept: "application/json" } });
  if (!res.ok) fail(`${url}: HTTP ${res.status}`);
  return res.json();
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.help || !args.site) {
    console.log(
      "usage: node scripts/codenow-build.mjs --site <id> --console <url> [--pubkey <b64>] [--name <app name>]\n" +
        "         [--updater-pubkey <key> --updater-endpoint <url>] [--dry-run] [-- <tauri build args>]",
    );
    process.exit(args.help ? 0 : 1);
  }
  const site = args.site;
  if (!SITE_ID.test(site))
    fail("--site: lowercase letters, digits and '-', at most 32 chars");
  if (!args.console) fail("--console is required");
  const consoleUrl = args.console.replace(/\/+$/, "");
  if (!/^https:\/\//.test(consoleUrl) && !args["allow-http"])
    fail("--console must be https (pass --allow-http 1 for local testing)");

  // 1. Signing key + site config.
  let pubkey = args.pubkey;
  if (!pubkey) {
    const pk = await getJSON(`${consoleUrl}/api/public/pubkey`);
    pubkey = pk.public_key;
    console.warn(
      `codenow-build: using the console's public key (${pk.key_id}); pass --pubkey to pin it`,
    );
  }
  const key = ed25519Key(pubkey);
  const signed = await getJSON(
    `${consoleUrl}/api/public/sites/${encodeURIComponent(site)}/config`,
  );
  const payload = Buffer.from(signed.payload, "base64");
  if (!verify(null, payload, key, Buffer.from(signed.signature, "base64")))
    fail("site config signature does not match the public key");
  const config = JSON.parse(payload.toString("utf8"));
  const appName = (
    args.name ||
    config.brand?.app_name ||
    config.name ||
    ""
  ).trim();
  if (!appName) fail("no app name: pass --name or set brand.app_name");

  // 2. Tauri config override.
  const updaterPubkey = args["updater-pubkey"];
  const updaterEndpoint = args["updater-endpoint"];
  if (Boolean(updaterPubkey) !== Boolean(updaterEndpoint))
    fail("--updater-pubkey and --updater-endpoint go together");
  if (updaterPubkey && !process.env.TAURI_SIGNING_PRIVATE_KEY && !args.dryRun)
    fail(
      "TAURI_SIGNING_PRIVATE_KEY is not set; updater artifacts must be signed with the key matching --updater-pubkey",
    );
  if (!updaterPubkey)
    console.warn(
      "codenow-build: no --updater-pubkey, auto-update is disabled for this build",
    );

  const override = {
    productName: appName,
    identifier: `com.codenow.${site}`,
    bundle: { createUpdaterArtifacts: Boolean(updaterPubkey) },
    plugins: {
      "deep-link": { desktop: { schemes: [`codenow-${site}`] } },
      updater: updaterPubkey
        ? { pubkey: updaterPubkey, endpoints: [updaterEndpoint] }
        : { pubkey: "", endpoints: [] },
    },
  };
  const overridePath = join(
    root,
    "src-tauri",
    "target",
    "codenow",
    `${site}.tauri.json`,
  );
  mkdirSync(dirname(overridePath), { recursive: true });
  writeFileSync(overridePath, JSON.stringify(override, null, 2) + "\n");

  const env = {
    CODENOW_SITE_ID: site,
    CODENOW_CONSOLE_URL: consoleUrl,
    CODENOW_CONFIG_PUBKEY: pubkey.trim(),
    CODENOW_APP_NAME: appName,
  };
  console.log(`site:       ${site} (${config.name ?? "?"})`);
  console.log(`app name:   ${appName}`);
  console.log(`identifier: ${override.identifier}`);
  console.log(`deep link:  codenow-${site}://auth`);
  console.log(`override:   ${overridePath}`);
  for (const [k, v] of Object.entries(env)) console.log(`${k}=${v}`);
  if (args.dryRun) return;

  // 3. Build.
  const r = spawnSync(
    "pnpm",
    ["tauri", "build", "--config", overridePath, ...args.extra],
    {
      cwd: root,
      stdio: "inherit",
      env: { ...process.env, ...env },
      shell: process.platform === "win32",
    },
  );
  process.exit(r.status ?? 1);
}

main().catch((e) => fail(e?.message ?? String(e)));
