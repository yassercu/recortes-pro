#!/usr/bin/env node
/**
 * Generates a stable RSA-2048 key pair for the unpacked Chromium MV3 extension.
 *
 * Chrome derives the extension ID from the SHA-256 of the DER-encoded public key:
 * the first 16 bytes are hex-encoded (32 chars) and every hex digit is mapped
 * 0-9a-f -> a-p.
 *
 * Usage:
 *   node scripts/gen-extension-key.mjs            # print public key + extension ID
 *   node scripts/gen-extension-key.mjs --write    # also write extension/EXTENSION_ID.txt
 *
 * The private key is intentionally never printed nor persisted: for unpacked
 * extensions only the public key (`manifest.key`) is required.
 */
import { createHash, generateKeyPairSync } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const HEX_TO_ID = "abcdefghijklmnop";

/**
 * Maps a hex string to the Chrome extension-ID alphabet (a-p).
 * @param {string} hex
 * @returns {string}
 */
function hexToExtensionId(hex) {
  let id = "";
  for (const char of hex) {
    const value = Number.parseInt(char, 16);
    if (Number.isNaN(value)) {
      throw new Error(`Invalid hex character in digest: ${char}`);
    }
    id += HEX_TO_ID[value];
  }
  return id;
}

const { publicKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
const publicDer = publicKey.export({ type: "spki", format: "der" });
const digest = createHash("sha256").update(publicDer).digest("hex");
const extensionId = hexToExtensionId(digest.slice(0, 32));
const base64Key = publicDer.toString("base64");

console.log(`PUBLIC_KEY=${base64Key}`);
console.log(`EXTENSION_ID=${extensionId}`);

if (process.argv.includes("--write")) {
  const scriptDir = dirname(fileURLToPath(import.meta.url));
  const outDir = join(scriptDir, "..", "extension");
  mkdirSync(outDir, { recursive: true });
  writeFileSync(join(outDir, "EXTENSION_ID.txt"), `${extensionId}\n`, "utf8");
  console.log(`Wrote ${join(outDir, "EXTENSION_ID.txt")}`);
}
