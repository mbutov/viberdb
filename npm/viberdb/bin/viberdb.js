#!/usr/bin/env node
// viberdb from npm (spec 019): runs the binary of this platform, which npm installed as the optional
// dependency @viberdb/<platform>-<arch>, with the arguments, stdin, stdout, stderr and the exit code passed
// through. VIBERDB_NPM=1 tells viberdb that npm, not `viberdb upgrade`, updates it. No network, no
// install script.
"use strict";

const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const KNOWN = ["darwin-arm64", "linux-x64", "win32-x64"];
const here = `${process.platform}-${process.arch}`;
const pkg = `@viberdb/${here}`;

function binary() {
  let dir;
  try {
    dir = path.dirname(require.resolve(`${pkg}/package.json`));
  } catch {
    if (KNOWN.includes(here)) {
      console.error(
        `viberdb: the package ${pkg} with the binary is missing (installed with --omit=optional?); ` +
          "install viberdb again with its optional dependencies"
      );
    } else {
      console.error(
        `viberdb: there is no binary for ${here} on npm; build it: ` +
          "cargo install --git https://github.com/mbutov/viberdb"
      );
    }
    process.exit(1);
  }
  const exe = path.join(dir, "bin", process.platform === "win32" ? "viberdb.exe" : "viberdb");
  if (process.platform !== "win32") {
    try {
      fs.accessSync(exe, fs.constants.X_OK);
    } catch {
      try {
        fs.chmodSync(exe, 0o755);
      } catch {
        // the run below says what is wrong
      }
    }
  }
  return exe;
}

const r = spawnSync(binary(), process.argv.slice(2), {
  stdio: "inherit",
  env: { ...process.env, VIBERDB_NPM: "1" },
  windowsHide: false,
});
if (r.error) {
  console.error(`viberdb: ${r.error.message}`);
  process.exit(1);
}
if (r.signal) {
  process.kill(process.pid, r.signal);
}
process.exit(r.status ?? 1);
