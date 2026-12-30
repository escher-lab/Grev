// Says which of the actions that GitHub's checks use have a newer version, and with --write names
// the newer ones instead. Each is named by its exact commit, so none of them changes by itself.
// Before each release somebody runs this, reads what changed in them, and has every check run
// before the new ones are kept.
//
//   node tools/release/actions.mjs
//   node tools/release/actions.mjs --write

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const folder = join(
  dirname(fileURLToPath(import.meta.url)),
  ...["..", "..", ".github", "workflows"],
);
const USED = /uses: ([\w-]+\/[\w-]+)@([0-9a-f]{40}) # v(\d+\.\d+\.\d+)$/gm;

/** The newest version of an action that is not a trial of one, and its commit. */
function newest(action) {
  const told = execFileSync("git", ["ls-remote", "--tags", `https://github.com/${action}`], {
    encoding: "utf8",
  });
  const versions = new Map();
  for (const line of told.split("\n")) {
    // A tag with words of its own is listed twice, and the second one names the commit.
    const [, commit, version] =
      /^(\w{40})\trefs\/tags\/v(\d+\.\d+\.\d+)(?:\^\{\})?$/.exec(line) ?? [];
    if (commit) {
      versions.set(version, commit);
    }
  }
  const parts = (version) => version.split(".").map(Number);
  const [last] = [...versions].sort(([a], [b]) => {
    const [x, y] = [parts(a), parts(b)];
    return y[0] - x[0] || y[1] - x[1] || y[2] - x[2];
  });
  return last;
}

const files = readdirSync(folder)
  .filter((name) => name.endsWith(".yml"))
  .map((name) => ({ path: join(folder, name), text: readFileSync(join(folder, name), "utf8") }));
const uses = files.flatMap(({ text }) => [...text.matchAll(USED)]);
const counted = files.flatMap(({ text }) => [...text.matchAll(/uses: [^.\s]/g)]).length;
if (uses.length !== counted) {
  throw new Error("An action is not named by its commit, with its version behind it.");
}
for (const action of new Set(uses.map(([, name]) => name))) {
  const [version, commit] = newest(action);
  const old = uses.find(([, name, used]) => name === action && used !== commit);
  if (old) {
    console.log(`${action}: v${old[3]}, and v${version} is out.`);
    console.log(
      `  https://github.com/${action}/compare/${old[2].slice(0, 12)}...${commit.slice(0, 12)}`,
    );
  } else {
    console.log(`${action}: v${version} is the newest.`);
  }
  for (const file of files) {
    file.text = file.text.replaceAll(USED, (all, name) => {
      return name === action ? `uses: ${action}@${commit} # v${version}` : all;
    });
  }
}
if (process.argv.includes("--write")) {
  for (const { path, text } of files) {
    writeFileSync(path, text);
  }
}
