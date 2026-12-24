// The npm way end to end on this machine (spec 019 SC-002): node npm/check.mjs BINARY
// packs the launcher and the package of this platform with BINARY, installs both into a temporary prefix,
// and runs `viberdb --version` through npx; it must print the version of the package.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { platformPackage } from "./platform.mjs";

const binary = path.resolve(process.argv[2] ?? "");
const here = path.dirname(fileURLToPath(import.meta.url));
const launcher = path.join(here, "viberdb");
const version = JSON.parse(fs.readFileSync(path.join(launcher, "package.json"), "utf8")).version;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "viberdb-npm-"));
const npm = process.platform === "win32" ? "npm.cmd" : "npm";
const npx = process.platform === "win32" ? "npx.cmd" : "npx";
const run = (cmd, args, opts = {}) =>
  execFileSync(cmd, args, { encoding: "utf8", shell: process.platform === "win32", ...opts }).trim();

const target = `${process.platform}-${process.arch}`;
const plat = platformPackage(target, binary, version, path.join(tmp, "platform"));
const tarballs = [plat, launcher].map((dir) => path.join(tmp, run(npm, ["pack", dir, "--pack-destination", tmp]).split("\n").pop()));
const prefix = path.join(tmp, "prefix");
fs.mkdirSync(prefix);
run(npm, ["install", "--prefix", prefix, "--no-audit", "--no-fund", ...tarballs]);
const got = run(npx, ["--prefix", prefix, "--no-install", "viberdb", "--version"], { cwd: prefix });
if (got !== version) {
  console.error(`npx viberdb --version printed ${JSON.stringify(got)}, the package is ${version}`);
  process.exit(1);
}
const err = (() => {
  try {
    run(npx, ["--prefix", prefix, "--no-install", "viberdb", "upgrade"], { cwd: prefix, stdio: "pipe" });
    return "";
  } catch (e) {
    return String(e.stderr);
  }
})();
if (!err.includes("comes from an npm package")) {
  console.error(`viberdb upgrade from npm: ${JSON.stringify(err)}`);
  process.exit(1);
}
console.log(`npx viberdb --version: ${got}; upgrade defers to npm`);
fs.rmSync(tmp, { recursive: true, force: true });
