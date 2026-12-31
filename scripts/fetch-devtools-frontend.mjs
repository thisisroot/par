#!/usr/bin/env node
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");
const lockPath = path.join(repoRoot, "core", "devtools-frontend.lock.json");
const cacheDir = path.join(repoRoot, "core", ".devtools-cache");

function sha256File(filePath) {
  const hash = crypto.createHash("sha256");
  hash.update(fs.readFileSync(filePath));
  return hash.digest("hex");
}

async function downloadFile(url, dest) {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`Failed to download ${url}: HTTP ${res.status} ${res.statusText}`);
  }
  const buf = Buffer.from(await res.arrayBuffer());
  fs.writeFileSync(dest, buf);
}

async function main() {
  const lock = JSON.parse(fs.readFileSync(lockPath, "utf8"));
  const { revision, url, sha256: expectedSha256 } = lock;
  if (!revision || !url || !expectedSha256) {
    throw new Error(`Invalid lockfile at ${lockPath}`);
  }

  fs.mkdirSync(cacheDir, { recursive: true });
  const rawZip = path.join(cacheDir, `devtools-frontend-${revision}.zip`);
  const strippedZip = path.join(cacheDir, `devtools-frontend-stripped-${revision}.zip`);
  const strippedMarker = path.join(cacheDir, `devtools-frontend-stripped-${revision}.sha256`);

  if (!fs.existsSync(rawZip)) {
    console.log(`[devtools] Downloading official Chromium rev ${revision} frontend...`);
    await downloadFile(url, rawZip);
  }

  const actualSha256 = sha256File(rawZip);
  if (actualSha256.toLowerCase() !== expectedSha256.toLowerCase()) {
    throw new Error(
      `[devtools] SHA-256 MISMATCH for ${rawZip}!\n` +
      `  Expected: ${expectedSha256}\n` +
      `  Actual:   ${actualSha256}\n` +
      `Refusing to build with unverified DevTools frontend.`
    );
  }
  console.log(`[devtools] Verified SHA-256: ${actualSha256}`);

  if (
    fs.existsSync(strippedZip) &&
    fs.existsSync(strippedMarker) &&
    fs.readFileSync(strippedMarker, "utf8").trim() === actualSha256
  ) {
    const stat = fs.statSync(strippedZip);
    console.log(`[devtools] Stripped bundle up to date (${(stat.size / 1024 / 1024).toFixed(2)} MB).`);
    return;
  }

  const stageDir = path.join(cacheDir, `stage-${revision}`);
  fs.rmSync(stageDir, { recursive: true, force: true });
  fs.mkdirSync(stageDir, { recursive: true });

  console.log(`[devtools] Extracting and stripping non-en-US locales and source maps...`);
  if (process.platform === "win32") {
    execFileSync(
      "powershell",
      [
        "-NoProfile",
        "-Command",
        `Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::ExtractToDirectory('${rawZip.replace(/'/g, "''")}', '${stageDir.replace(/'/g, "''")}')`,
      ],
      { stdio: "inherit" }
    );
  } else {
    execFileSync("unzip", ["-q", rawZip, "-d", stageDir], { stdio: "inherit" });
  }

  // Locate front_end directory inside extracted archive
  const candidates = [
    path.join(stageDir, "devtools-frontend", "front_end"),
    path.join(stageDir, "devtools-frontend", "gen", "third_party", "devtools-frontend", "src", "front_end"),
    path.join(stageDir, "gen", "third_party", "devtools-frontend", "src", "front_end"),
    path.join(stageDir, "front_end"),
  ];
  const frontEndDir = candidates.find((c) => fs.existsSync(path.join(c, "devtools_app.html")));
  if (!frontEndDir) {
    throw new Error(`[devtools] Could not find devtools_app.html in extracted archive under ${stageDir}`);
  }

  // Strip non-en-US locales and any .map files
  let removedFiles = 0;
  let keptFiles = 0;
  const walk = (dir) => {
    for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, ent.name);
      if (ent.isDirectory()) {
        walk(full);
      } else {
        const rel = path.relative(frontEndDir, full).replace(/\\/g, "/");
        const isOtherLocale =
          rel.startsWith("core/i18n/locales/") &&
          ent.name !== "en-US.json" &&
          ent.name !== "en-US.json.gz";
        const isMap = ent.name.endsWith(".map");
        if (isOtherLocale || isMap) {
          fs.unlinkSync(full);
          removedFiles++;
        } else {
          keptFiles++;
        }
      }
    }
  };
  walk(frontEndDir);

  // Copy Chromium BSD-3-Clause LICENSE into the stripped bundle if present
  const licenseCandidates = [
    path.join(stageDir, "devtools-frontend", "LICENSE"),
    path.join(stageDir, "LICENSE"),
  ];
  const foundLicense = licenseCandidates.find((p) => fs.existsSync(p));
  if (foundLicense) {
    fs.copyFileSync(foundLicense, path.join(frontEndDir, "LICENSE"));
  }

  // Repack stripped front_end into a single zip for clean embedding
  if (fs.existsSync(strippedZip)) fs.unlinkSync(strippedZip);
  if (process.platform === "win32") {
    execFileSync(
      "powershell",
      [
        "-NoProfile",
        "-Command",
        `Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::CreateFromDirectory('${frontEndDir.replace(/'/g, "''")}', '${strippedZip.replace(/'/g, "''")}', [System.IO.Compression.CompressionLevel]::Optimal, $false)`,
      ],
      { stdio: "inherit" }
    );
  } else {
    execFileSync("zip", ["-qr", strippedZip, "."], { cwd: frontEndDir, stdio: "inherit" });
  }

  fs.writeFileSync(strippedMarker, actualSha256 + "\n", "utf8");
  fs.rmSync(stageDir, { recursive: true, force: true });

  const stat = fs.statSync(strippedZip);
  console.log(
    `[devtools] Prepared stripped bundle: ${keptFiles} files kept (${removedFiles} locales/maps stripped), ${(stat.size / 1024 / 1024).toFixed(2)} MB zipped.`
  );
}

main().catch((err) => {
  console.error(err.message || err);
  process.exit(1);
});
