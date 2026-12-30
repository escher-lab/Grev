// What a release needs besides its installer. `.github/workflows/release.yml` runs it.
//
//   node tools/release/release.mjs check v0.1.0
//       whether the tag, the version and the words about it agree, and updates go to this project
//   node tools/release/release.mjs make <folder>
//       for the installer and its signature in that folder: its checksum, the file that installed
//       copies read to learn of it (latest.json), and the words of its page (page.md)
//
// A tag such as v0.1.0-try.1 is a trial of all this for version 0.1.0. Its release is a draft that
// says so, and is to be deleted.

import { createHash, createPublicKey, verify } from "node:crypto";
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const PROJECT = "https://github.com/escher-lab/Grev";

const read = (...path) => readFileSync(join(root, ...path), "utf8");

/** The version that a tag is for, and whether it is only a trial. */
export function versionOf(tag) {
  const [, version, trial] = /^v(\d+\.\d+\.\d+)(-try\.\d+)?$/.exec(tag) ?? [];
  if (!version) {
    throw new Error(`${tag} is not a version's tag, such as v0.1.0, or v0.1.0-try.1 for a trial.`);
  }
  return { version, trial: trial !== undefined };
}

/** What changed in a version, as CHANGELOG.md says. */
export function news(version, changelog) {
  const parts = changelog.split(/^## /m).slice(1);
  const part = parts.find((each) => each.split("\n")[0].trim() === version);
  const words = part?.slice(part.indexOf("\n")).trim();
  if (!words) {
    throw new Error(`CHANGELOG.md does not say what changed in ${version}.`);
  }
  return words;
}

/** Whether `signature` is one that `key` made for `file`, as version `version`. Both are as Tauri
 *  writes them: minisign's, in Base64. Installed copies ask the same before they run an update. */
export function isSigned({ file, signature, key, version }) {
  const lines = (text) => Buffer.from(text, "base64").toString("utf8").split("\n");
  const known = Buffer.from(lines(key)[1], "base64");
  const [, signed, comment, sealed] = lines(signature);
  const given = Buffer.from(signed, "base64");
  // Two letters for the method, eight bytes for the key's name, and then the signature itself.
  const sameKey = given.subarray(2, 10).equals(known.subarray(2, 10));
  if (given.subarray(0, 2).toString() !== "ED" || !sameKey) {
    return false;
  }
  const publicKey = createPublicKey({
    key: { kty: "OKP", crv: "Ed25519", x: known.subarray(10).toString("base64url") },
    format: "jwk",
  });
  const made = given.subarray(10);
  const said = comment.replace(/^trusted comment: /, "");
  return (
    verify(null, createHash("blake2b512").update(file).digest(), publicKey, made) &&
    verify(
      null,
      Buffer.concat([made, Buffer.from(said)]),
      publicKey,
      Buffer.from(sealed, "base64"),
    ) &&
    said.split("\t").includes(`version:${version}`)
  );
}

/** The file that installed copies read to learn of a new version, as Tauri's updater has it. */
export const listOf = ({ version, notes, signature, url }) => ({
  version,
  notes,
  pub_date: new Date().toISOString().replace(/\.\d+Z$/, "Z"),
  platforms: { "windows-x86_64": { signature, url } },
});

export const workspaceVersion = () => /^version = "(.*)"$/m.exec(read("Cargo.toml"))[1];

export const updater = () =>
  JSON.parse(read("apps", "desktop", "src-tauri", "tauri.conf.json")).plugins.updater;

function check(tag) {
  const { version, trial } = versionOf(tag);
  if (version !== workspaceVersion()) {
    throw new Error(`The tag is for ${version}, and Cargo.toml says ${workspaceVersion()}.`);
  }
  news(version, read("CHANGELOG.md"));
  const {
    endpoints,
    dangerousInsecureTransportProtocol: insecure,
    requireSignedVersion,
  } = updater();
  const [place, ...more] = endpoints;
  if (place !== `${PROJECT}/releases/latest/download/latest.json` || more.length > 0 || insecure) {
    throw new Error(`Updates would be looked for at ${endpoints}.`);
  }
  if (!requireSignedVersion) {
    throw new Error("An older version could be passed off as a newer one: requireSignedVersion.");
  }
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `version=${version}\ntrial=${trial}\n`);
  }
  console.log(`${tag} is ${trial ? "a trial of" : "the release of"} version ${version}.`);
}

function make(folder) {
  const version = workspaceVersion();
  const name = `Grev_${version}_x64-setup.exe`;
  const file = readFileSync(join(folder, name));
  const signature = readFileSync(join(folder, `${name}.sig`), "utf8").trim();
  if (!isSigned({ file, signature, key: updater().pubkey, version })) {
    throw new Error(`The signature of ${name} is not one that installed copies would accept.`);
  }
  const { tag = `v${version}`, proof = `${PROJECT}/attestations` } = {
    tag: process.env.GITHUB_REF_NAME,
    proof: process.env.PROOF,
  };
  const { trial } = versionOf(tag);
  const notes = news(version, read("CHANGELOG.md"));
  const url = `${PROJECT}/releases/download/${tag}/${name}`;
  const latest = listOf({ version, notes, signature, url });
  const checksum = createHash("sha256").update(file).digest("hex");
  const said = { version, file: name, checksum, notes, proof, tag };
  const page = readFileSync(join(here, "page.md"), "utf8").replace(/\{(\w+)\}/g, (_, word) => {
    if (!(word in said)) {
      throw new Error(`page.md asks for ${word}, which nothing says.`);
    }
    return said[word];
  });
  const warning =
    "**This is only a trial of how a release is made. It is to be deleted, and never published.**\n\n";
  writeFileSync(join(folder, "latest.json"), `${JSON.stringify(latest, null, 2)}\n`);
  writeFileSync(join(folder, `${name}.sha256`), `${checksum}  ${name}\n`);
  writeFileSync(join(folder, "page.md"), trial ? warning + page : page);
  const made = `${name}: ${file.length} bytes, SHA-256 ${checksum}, signed for ${version}.`;
  // A notice stands on the run's own page, where everybody can read it and nobody can change it.
  console.log(process.env.GITHUB_ACTIONS ? `::notice title=What was made::${made}` : made);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [, , what, given] = process.argv;
  const work = { check, make }[what];
  if (!work || !given) {
    throw new Error("Say check and a tag, or make and a folder.");
  }
  work(given);
}
