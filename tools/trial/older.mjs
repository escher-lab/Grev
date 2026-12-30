// Builds what the trial on a clean Windows (installed.mjs) needs besides the installer that is
// tried: an older version of Grev, which looks for updates on its own computer, and signatures that
// it accepts and refuses. The keys are made here, for this trial alone. The key that real updates
// are signed with has nothing to do with it.
//
//   pnpm --filter @grev/desktop installer     first, for the installer that is tried
//   node tools/trial/older.mjs <folder>

import { execFileSync } from "node:child_process";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { workspaceVersion } from "../release/release.mjs";

/** Where the trial serves updates from. */
export const PORT = 4180;
/** The version that it begins with. */
export const OLDER = "0.0.1";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const desktop = join(root, "apps", "desktop");
const bundles = join(root, "target", "desktop", "release", "bundle", "nsis");
const installer = (version) => `Grev_${version}_x64-setup.exe`;

const tauri = (args, options = {}) =>
  execFileSync(
    process.execPath,
    [join(desktop, "node_modules", "@tauri-apps", "cli", "tauri.js"), ...args],
    { cwd: desktop, ...options },
  );

/** Makes all of it in `folder`. The keys are made in the folder `keys`, and are left there. */
export function build(folder, keys) {
  mkdirSync(folder, { recursive: true });
  const newer = join(bundles, installer(workspaceVersion()));
  for (const name of ["accepted", "refused"]) {
    const key = join(keys, name);
    tauri(["signer", "generate", "--ci", "--password", "", "--write-keys", key], {
      stdio: "ignore",
    });
    tauri(
      [
        ...["signer", "sign", "--private-key-path", key, "--password", ""],
        ...["--app-version", workspaceVersion(), newer],
      ],
      { stdio: "ignore" },
    );
    renameSync(`${newer}.sig`, join(folder, `${name}.sig`));
  }

  const settings = join(keys, "older.json");
  const updater = {
    pubkey: readFileSync(join(keys, "accepted.pub"), "utf8").trim(),
    endpoints: [`http://127.0.0.1:${PORT}/latest.json`],
    dangerousInsecureTransportProtocol: true,
  };
  writeFileSync(settings, JSON.stringify({ version: OLDER, plugins: { updater } }));
  tauri(
    [
      ...["build", "--ci", "--config", join("src-tauri", "tauri.installer.conf.json")],
      ...["--config", settings, "--", "--target-dir", "../../../target/desktop"],
    ],
    { stdio: "inherit" },
  );
  copyFileSync(join(bundles, installer(OLDER)), join(folder, installer(OLDER)));
  rmSync(join(bundles, installer(OLDER)));
  console.log(`Version ${OLDER}, to be updated to ${workspaceVersion()}, is in ${folder}.`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [, , folder] = process.argv;
  if (!folder) {
    throw new Error("Say which folder to put the older version in.");
  }
  const keys = mkdtempSync(join(tmpdir(), "grev-trial-keys-"));
  try {
    build(resolve(folder), keys);
  } finally {
    rmSync(keys, { recursive: true, force: true });
  }
}
