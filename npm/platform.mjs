// The npm package of one platform: node npm/platform.mjs OS-CPU BINARY VERSION OUTDIR
// (OS and CPU as Node.js names them: linux-x64, darwin-arm64, win32-x64). Used by release.yml and check.mjs.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export function platformPackage(target, binary, version, outdir) {
  const [os, cpu] = target.split("-");
  const exe = os === "win32" ? "viberdb.exe" : "viberdb";
  fs.mkdirSync(path.join(outdir, "bin"), { recursive: true });
  fs.copyFileSync(binary, path.join(outdir, "bin", exe));
  fs.chmodSync(path.join(outdir, "bin", exe), 0o755);
  const pkg = {
    name: `@viberdb/${target}`,
    version,
    description: `The viberdb binary for ${target} (used by the package viberdb).`,
    license: "MIT",
    repository: { type: "git", url: "git+https://github.com/mbutov/viberdb.git" },
    homepage: "https://mbutov.github.io/viberdb/",
    os: [os],
    cpu: [cpu],
    files: [`bin/${exe}`],
    publishConfig: { access: "public" },
  };
  fs.writeFileSync(path.join(outdir, "package.json"), JSON.stringify(pkg, null, 2) + "\n");
  fs.writeFileSync(
    path.join(outdir, "README.md"),
    `# @viberdb/${target}\n\nThe binary of [viberdb](https://github.com/mbutov/viberdb) for ${target}. ` +
      "Install the package `viberdb` instead: `npx viberdb --help`.\n"
  );
  return outdir;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [target, binary, version, outdir] = process.argv.slice(2);
  if (!outdir) {
    console.error("usage: node npm/platform.mjs OS-CPU BINARY VERSION OUTDIR");
    process.exit(2);
  }
  platformPackage(target, binary, version, outdir);
}
