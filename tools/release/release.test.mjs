// node --test tools/release/

import assert from "node:assert/strict";
import { createHash, createPublicKey, generateKeyPairSync, sign } from "node:crypto";
import { test } from "node:test";
import { isSigned, news, updater, versionOf } from "./release.mjs";

const { privateKey } = generateKeyPairSync("ed25519");
const NAME = Buffer.from("8 bytes!");
const base64 = (text) => Buffer.from(text).toString("base64");

/** A key and a signature as Tauri writes them. */
function signed(file, version, by = privateKey) {
  const raw = Buffer.from(createPublicKey(privateKey).export({ format: "jwk" }).x, "base64url");
  const key = Buffer.concat([Buffer.from("Ed"), NAME, raw]).toString("base64");
  const made = sign(null, createHash("blake2b512").update(file).digest(), by);
  const said = `timestamp:1\tfile:a.exe\tversion:${version}`;
  const sealed = sign(null, Buffer.concat([made, Buffer.from(said)]), by).toString("base64");
  const whole = Buffer.concat([Buffer.from("ED"), NAME, made]).toString("base64");
  return {
    key: base64(`untrusted comment: a key\n${key}\n`),
    signature: base64(`untrusted comment: made\n${whole}\ntrusted comment: ${said}\n${sealed}\n`),
  };
}

test("a tag is a version's, or a trial of one", () => {
  assert.deepEqual(versionOf("v0.1.0"), { version: "0.1.0", trial: false });
  assert.deepEqual(versionOf("v0.1.0-try.2"), { version: "0.1.0", trial: true });
  for (const tag of ["0.1.0", "v0.1", "v0.1.0-beta", "v0.1.0.1", "main"]) {
    assert.throws(() => versionOf(tag), /not a version's tag/);
  }
});

test("what changed is what stands under the version's name, and has to be there", () => {
  const changelog = "# What changed\n\n## 0.2.0\n\n- This.\n- That.\n\n## 0.1.0\n\nThe first.\n";
  assert.equal(news("0.2.0", changelog), "- This.\n- That.");
  assert.equal(news("0.1.0", changelog), "The first.");
  assert.throws(() => news("0.1", changelog), /does not say/);
  assert.throws(() => news("0.3.0", `${changelog}\n## 0.3.0\n`), /does not say/);
});

test("updates are checked against the key that installed copies know", () => {
  const [, words] = Buffer.from(updater().pubkey, "base64").toString("utf8").split("\n");
  const key = Buffer.from(words, "base64");
  assert.equal(key.length, 42);
  assert.equal(key.subarray(0, 2).toString(), "Ed");
  // The key's own name. With another key here, no copy that is installed could update any more.
  assert.equal(key.readBigUInt64LE(2).toString(16).toUpperCase(), "EAE8FE2B3DFD991B");
});

test("a signature is good for one file, one key and one version", () => {
  const file = Buffer.from("an installer");
  const good = signed(file, "0.2.0");
  assert.ok(isSigned({ file, ...good, version: "0.2.0" }));
  assert.ok(!isSigned({ file: Buffer.from("another"), ...good, version: "0.2.0" }));
  assert.ok(!isSigned({ file, ...good, version: "0.3.0" }));
  const other = generateKeyPairSync("ed25519").privateKey;
  assert.ok(!isSigned({ file, ...signed(file, "0.2.0", other), version: "0.2.0" }));
});
