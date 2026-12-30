// Writes THIRD-PARTY-NOTICES.md at the top of the project: the licences of what others made that
// Grev ships. That is PDFium, with everything built into it, PaddleOCR's models, the typeface, the
// data that Typst carries, and every crate and package that is part of the program, those that
// others depend on included. The app shows the file under About Grev.
//
//   node tools/native/fetch.mjs            once, for PDFium's licences
//   node tools/notices/write.mjs
//   node tools/notices/write.mjs --check   writes nothing, and fails if the file is out of date

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { byName, filesIn, opened, read, Texts } from "./licences.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");

const run = (program, ...args) =>
  execFileSync(program, args, { cwd: root, encoding: "utf8", maxBuffer: 256 * 1024 * 1024 });

const metadata = JSON.parse(run("cargo", "metadata", "--format-version", "1", "--locked"));

const pdfium = join(metadata.target_directory, "native", "licenses", "pdfium");
if (!existsSync(pdfium)) {
  throw new Error(`${pdfium} is missing: run node tools/native/fetch.mjs first.`);
}

// What each licence that comes with PDFium is for. A file not named here is still given, under
// its own name.
const PARTS = new Map([
  ["pdfium.txt", ["PDFium", "BSD-3-Clause; some parts Apache-2.0"]],
  ["abseil.txt", ["Abseil", "Apache-2.0"]],
  ["agg23.txt", ["Anti-Grain Geometry 2.3", "its own permissive licence"]],
  ["dragonbox-Apache2-LLVM.txt", ["Dragonbox", "Apache-2.0 with LLVM exceptions, or BSL-1.0"]],
  ["dragonbox-Boost.txt", ["Dragonbox, its second licence", "BSL-1.0"]],
  ["fast_float.txt", ["fast_float", "MIT"]],
  ["freetype.txt", ["FreeType", "the FreeType License"]],
  ["harfbuzz.txt", ["HarfBuzz", "the Old MIT licence"]],
  ["highway.txt", ["Highway", "Apache-2.0"]],
  ["icu.txt", ["ICU", "Unicode License V3"]],
  ["lcms.txt", ["Little CMS", "MIT"]],
  ["libjpeg_turbo.md", ["libjpeg-turbo", "IJG and BSD-3-Clause"]],
  ["libjpeg_turbo.ijg", ["libjpeg-turbo, the Independent JPEG Group's notes", "IJG"]],
  ["libopenjpeg.txt", ["OpenJPEG", "BSD-2-Clause"]],
  ["libpng.txt", ["libpng", "the PNG Reference Library License version 2"]],
  ["llvm-libc.txt", ["LLVM's libc", "Apache-2.0 with LLVM exceptions"]],
  ["simdutf.txt", ["simdutf", "MIT"]],
  ["zlib.txt", ["zlib", "Zlib"]],
]);

// The models tools/native/fetch.mjs downloads. Keep in step with it.
const MODELS = [
  ["PP-OCRv5 mobile text detection", "PaddlePaddle/PP-OCRv5_mobile_det_onnx"],
  ["PP-OCRv5 mobile recognition of Latin script", "PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx"],
];

// The files of crates whose wording is that of the licence itself, with nothing of the crate's own.
const STANDARD = new Map([
  ["LICENSE-MIT", "MIT"],
  ["LICENSE-APACHE", "Apache-2.0"],
  ["LICENSE-0BSD", "0BSD"],
]);

// What Lingui needs to build an interface, and never while one runs.
const ONLY_TO_BUILD = new Set(["@lingui/babel-plugin-lingui-macro", "@lingui/conf"]);

const IN_RUST = new Set(["cfg-if", "hashbrown", "rustc-demangle"]);

const fence = (text) => `\`\`\`text\n${text}\n\`\`\``;

const texts = new Texts();

// The crates that are part of the program on Windows: not those that only help to build or to test
// it.
function crates() {
  const packages = new Map(metadata.packages.map((pkg) => [`${pkg.name} v${pkg.version}`, pkg]));
  const tree = run(
    ...["cargo", "tree", "--locked", "--package", "grev-desktop", "--prefix", "none"],
    ...["--edges", "normal,no-proc-macro", "--target", "x86_64-pc-windows-msvc"],
    ...["--format", "{p}"],
  );
  const names = tree.split("\n").flatMap((line) => /^\S+ v\S+/.exec(line)?.[0] ?? []);
  const ours = new Set(metadata.workspace_members);
  const shipped = [...new Set(names)]
    .sort(byName)
    .map((name) => packages.get(name))
    .filter((pkg) => !ours.has(pkg.id));
  const files = new Map(shipped.map((pkg) => [pkg, opened(filesIn(dirname(pkg.manifest_path)))]));
  // For the makers that send no licence along with a crate.
  for (const { file, text } of [...files.values()].flat()) {
    const licence = STANDARD.get(file);
    if (licence) {
      texts.standard(licence, text);
    }
  }
  return shipped.map((pkg) => {
    const same = shipped.find((other) => {
      return other.repository === pkg.repository && files.get(other).length > 0;
    });
    const authors = pkg.authors.map((author) => author.replace(/\s*<.*>/, "")).join(", ");
    return texts.describe({
      name: `${pkg.name} ${pkg.version}`,
      files: files.get(files.get(pkg).length > 0 ? pkg : (same ?? pkg)),
      stated: pkg.license,
      authors: authors || `its makers (${pkg.repository})`,
    });
  });
}

// The packages that are part of the interface, as installed.
function packages() {
  const found = new Map();
  const look = (folder) => {
    const manifest = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
    const name = `${manifest.name} ${manifest.version}`;
    if (found.has(name)) {
      return;
    }
    found.set(name, { folder, manifest });
    for (const needed of Object.keys(manifest.dependencies ?? {})) {
      if (!ONLY_TO_BUILD.has(needed)) {
        look(installed(needed, folder));
      }
    }
  };
  look(realpathSync(join(root, "apps", "desktop", "ui")));
  return (
    [...found]
      // The typeface is given in a part of its own.
      .filter(([name]) => !name.startsWith("@grev/") && !name.startsWith("@fontsource"))
      .sort(([a], [b]) => byName(a, b))
      .map(([name, { folder, manifest }]) => {
        const author = manifest.author?.name ?? manifest.author ?? "its makers";
        return texts.describe({
          name,
          files: opened(filesIn(folder)),
          stated: manifest.license,
          authors: author.replace(/\s*<.*>/, ""),
        });
      })
  );
}

// Where a package that another needs is installed: beside it, or beside what it is inside of.
function installed(name, folder) {
  const beside = join(folder, "node_modules", ...name.split("/"));
  if (existsSync(beside)) {
    return realpathSync(beside);
  }
  if (dirname(folder) === folder) {
    throw new Error(`${name} is not installed: run pnpm install first.`);
  }
  return installed(name, dirname(folder));
}

// Rust's own library is part of every program made with it, and comes with the licences of what is
// inside it. On Windows that is these crates.
function rustLibrary() {
  const file = join(run("rustc", "--print", "sysroot").trim(), "share", "doc", "rust");
  const page = read(join(file, "COPYRIGHT-library.html"));
  const plain = (html) =>
    html
      .replace(/<[^>]*>/g, "")
      .replace(/&#(\d+);/g, (_, code) => String.fromCodePoint(Number(code)))
      .replace(
        /&(lt|gt|quot|amp);/g,
        (_, name) => ({ lt: "<", gt: ">", quot: '"', amp: "&" })[name],
      )
      .trim();
  return page
    .split("<h3>")
    .slice(1)
    .flatMap((part) => {
      const [, name, version] = /([\w-]+)-(\d+\.\d+\.\d+\S*)<\/h3>/.exec(part);
      if (!IN_RUST.has(name)) {
        return [];
      }
      const notices = part.matchAll(/<summary>(.*?)<\/summary>\s*<pre>(.*?)<\/pre>/gs);
      return texts.describe({
        name: `${name} ${version}`,
        files: [...notices].map(([, file, text]) => ({ file: plain(file), text: plain(text) })),
        stated: plain(/<b>License:<\/b>(.*?)<\/p>/s.exec(part)[1]),
        authors: "its makers",
      });
    });
}

// The interface's typeface, which travels inside it.
const typeface = read(
  join(
    root,
    "apps",
    "desktop",
    "ui",
    "node_modules",
    "@fontsource-variable",
    "hanken-grotesk",
    "LICENSE",
  ),
);

// What Typst's assets build into every program that sets PDFs, from the notice that comes with
// them. Its typefaces are left out of Grev, so their parts of the notice are too; the parts
// for what is built in are kept, in the order the notice gives them.
const typstAssets = metadata.packages.find((pkg) => pkg.name === "typst-assets");
if (!typstAssets) {
  throw new Error("typst-assets is not among the crates: has grev-print gone?");
}
const typstNotice = read(join(dirname(typstAssets.manifest_path), "NOTICE"))
  .split(/^=+\s*$/m)
  .map((part) => part.trim())
  .filter((part) => /files\/(html|mathml)\/|Foxit\*?/.test(part) && !/files\/icc\//.test(part));
if (typstNotice.length !== 3) {
  throw new Error(`typst-assets' notice has changed: ${typstNotice.length} parts matched, not 3.`);
}

// One line for each crate or package: its licence, the number of the text, and whose it is. Where
// the text is given for it alone, that says whose.
function list(entries) {
  return entries
    .map(({ name, licences }) => {
      const each = licences.map(({ licence, text, whose }) => {
        const own = text.names.length > 1 && whose.length > 0 ? `: ${whose.join("; ")}` : "";
        return `${licence} (text ${text.number})${own}`;
      });
      return `- **${name}**, ${each.join(". And ")}`;
    })
    .join("\n");
}

const parts = readdirSync(join(pdfium, "licenses"))
  .sort((a, b) => (b === "pdfium.txt") - (a === "pdfium.txt") || byName(a, b))
  .map((file) => {
    const [name, licence] = PARTS.get(file) ?? [file, "as given"];
    return `### ${name}\n\nUnder ${licence}.\n\n${fence(read(join(pdfium, "licenses", file)))}`;
  });

const theirs = crates();
const ours = packages();
const rust = rustLibrary();

// What is inside a crate and was made by others still. Typst's is given above.
const inside = theirs
  .filter(({ name, parts }) => parts.length > 0 && !name.startsWith("typst-assets "))
  .map(({ name, parts }) => `### In ${name}\n\n${parts.map(fence).join("\n\n")}`);

const licences = texts.all().map(({ number, licence, whole, same, names }) => {
  const shared = names.length > 1;
  const title = shared ? licence : `${licence}, for ${names[0]}`;
  return `### Text ${number}: ${title}\n\n${fence(shared ? same : whole)}`;
});

const notices = `# Third-party notices

Grev is built on the work of others. Nearly all of it is under permissive licences. Two sets of
data inside Typst are not, and \`GPL-EXCEPTION.md\` says how they may be part of Grev. This
file gives the licences of everything that others made and Grev ships: what lies beside the
program, and every crate and package inside it.

Written by \`tools/notices/write.mjs\`; edit that, not this.

## PDFium

Grev reads PDFs with PDFium, as built by Benoit Blanchon's pdfium-binaries project
(github.com/bblanchon/pdfium-binaries), and loaded at run time from a library beside the
program. The build is under the MIT licence:

${fence(read(join(pdfium, "LICENSE")))}

PDFium, and the libraries built into it, are under these licences.

Portions of this software are copyright © The FreeType Project (www.freetype.org). All
rights reserved.

This software is based in part on the work of the Independent JPEG Group.

${parts.join("\n\n")}

## PaddleOCR's models

Grev recognises the text in photos and scans with PaddleOCR's models, as PaddlePaddle
publishes them in ONNX form on Hugging Face, under the Apache License 2.0, whose text is given
under PDFium's Abseil, above:

${MODELS.map(([name, repository]) => `- ${name}: huggingface.co/${repository}`).join("\n")}

They are run by rten, in Rust, so no other program is shipped to run them.

## Hanken Grotesk

The interface is set in Hanken Grotesk, which travels inside it, and so are the PDFs Grev
makes, from the face's variable fonts built into the program. It is under the SIL Open Font
License 1.1:

${fence(typeface)}

## Typst, and the data it carries

Grev sets PDFs with Typst (typst.app), under the Apache License 2.0, whose text is given under
PDFium's Abseil, above. Typst carries data inside every program that has it, which cannot be left
out though Grev uses little of it:

- Citation styles and locales from the Citation Style Language project, in the hayagriva crate,
  under Creative Commons Attribution-ShareAlike 3.0 (creativecommons.org/licenses/by-sa/3.0/).
  That licence covers the styles and locales alone, not Grev.
- Syntax definitions for showing code, from the bat project, in the two-face crate, each under
  its own permissive licence, as two-face's acknowledgements list them.
- Hyphenation patterns, in the hypher crate, each under the licence it states: the LPPL, MPL,
  MIT or BSD-3-Clause.
- Unicode's line-breaking data, from ICU, under the Unicode License V3, whose text is given in
  full under ICU, above.
- Colour profiles under Creative Commons Zero 1.0, and the parts below, in the typst-assets
  crate, as its notice gives them:

${typstNotice.map(fence).join("\n\n")}

## Rust's own library

Every program made with Rust has Rust's own library in it: under MIT or Apache-2.0, copyright The
Rust Project Developers (thanks.rust-lang.org). It has parts of LLVM's compiler-rt in it, under
Apache-2.0 with LLVM exceptions, copyright 2003-2019 University of Illinois at Urbana-Champaign;
Unicode's data, under the Unicode License V3, copyright 1991-2024 Unicode, Inc; parts of the
Crossbeam project, under MIT or Apache-2.0, copyright 2019 The Crossbeam Project Developers; and
these crates:

${list(rust)}

## WebView2's loader

Grev shows its pages with WebView2, which is a part of Windows. What finds it is Microsoft's, and is
built into the program:

${fence(read(join(here, "webview2.txt")))}

## The installer

Grev's installer, and what removes Grev again, are made with NSIS (nsis.sourceforge.io), copyright
1999-2026 its contributors, under the zlib/libpng licence. They are packed by its LZMA module, by Igor
Pavlov and Amir Szekely, who let it be part of any installer.

## Crates

The Rust crates that are part of the program, those that others depend on included: each with its
licence, the number of the licence's text under "Texts" below, and whose it is, as that text says.
The source of each is at crates.io, under its name and version.

${list(theirs)}

${inside.join("\n\n")}

## Packages

The packages that are part of the interface, those that others depend on included. The source of each
is at npmjs.com, under its name and version.

${list(ours)}

## Texts

${licences.join("\n\n")}
`;

const target = join(root, "THIRD-PARTY-NOTICES.md");
const counted = `${theirs.length} crates, ${ours.length} packages, ${licences.length} texts`;
if (!process.argv.includes("--check")) {
  writeFileSync(target, notices);
  console.log(`Wrote THIRD-PARTY-NOTICES.md: ${counted}.`);
} else if (`${read(target)}\n` === notices) {
  console.log(`THIRD-PARTY-NOTICES.md is what ships: ${counted}.`);
} else {
  console.error("THIRD-PARTY-NOTICES.md is not what ships: run node tools/notices/write.mjs.");
  process.exitCode = 1;
}
