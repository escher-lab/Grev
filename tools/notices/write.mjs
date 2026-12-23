// Writes THIRD-PARTY-NOTICES.md at the top of the project: the licences of what others made
// that Grev ships. PDFium, with everything built into it, PaddleOCR's models, the typeface, and
// the data Typst carries inside the program are given in full, from the licences that come with
// them. The crates and packages Grev depends on directly are listed with their licences. The
// notices of every crate and package, those they depend on too, are made for the first release.
//
//   node tools/native/fetch.mjs        once, for PDFium's licences
//   node tools/notices/write.mjs

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");

const metadata = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
  }),
);

const pdfium = join(metadata.target_directory, "native", "licenses", "pdfium");
if (!existsSync(pdfium)) {
  throw new Error(`${pdfium} is missing: run node tools/native/fetch.mjs first.`);
}

const read = (path) => readFileSync(path, "utf8").replace(/\r\n/g, "\n").trimEnd();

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

const fence = (text) => `\`\`\`text\n${text}\n\`\`\``;

// The crates each part of Grev depends on directly, outside the project itself: not those
// used only to build or test it.
function crates() {
  const members = new Set(metadata.workspace_members);
  const packages = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
  const direct = new Map();
  for (const node of metadata.resolve.nodes) {
    if (!members.has(node.id)) {
      continue;
    }
    for (const dep of node.deps) {
      const shipped = dep.dep_kinds.some((kind) => kind.kind === null);
      if (shipped && !members.has(dep.pkg)) {
        const pkg = packages.get(dep.pkg);
        direct.set(`${pkg.name} ${pkg.version}`, pkg);
      }
    }
  }
  return [...direct.values()].sort((a, b) => a.name.localeCompare(b.name));
}

// The packages the interface depends on directly, as installed.
function packages() {
  const ui = join(root, "apps", "desktop", "ui");
  const manifest = JSON.parse(readFileSync(join(ui, "package.json"), "utf8"));
  return Object.keys(manifest.dependencies ?? {})
    .sort()
    .map((name) => {
      const installed = JSON.parse(
        readFileSync(join(ui, "node_modules", ...name.split("/"), "package.json"), "utf8"),
      );
      return { name, version: installed.version, license: installed.license ?? "not stated" };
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

// A table with its columns lined up, as the formatter keeps Markdown.
function table(rows) {
  const lines = [
    ["Name", "Version", "Licence"],
    ...rows.map((row) => [row.name, row.version, row.license ?? "not stated"]),
  ];
  const widths = [0, 1, 2].map((column) => Math.max(...lines.map((line) => line[column].length)));
  const line = (cells) => `| ${cells.map((cell, at) => cell.padEnd(widths[at])).join(" | ")} |`;
  return [
    line(lines[0]),
    line(widths.map((width) => "-".repeat(width))),
    ...lines.slice(1).map(line),
  ].join("\n");
}

const parts = readdirSync(join(pdfium, "licenses"))
  .sort((a, b) => (a === "pdfium.txt" ? -1 : b === "pdfium.txt" ? 1 : a.localeCompare(b)))
  .map((file) => {
    const [name, licence] = PARTS.get(file) ?? [file, "as given"];
    return `### ${name}\n\nUnder ${licence}.\n\n${fence(read(join(pdfium, "licenses", file)))}`;
  });

const notices = `# Third-party notices

Grev is built on the work of others. Nearly all of it is under permissive licences. Two sets of
data inside Typst are not, and \`LICENSE-EXCEPTION.md\` says how they may be part of Grev. This
file gives the licences of what Grev ships beside its own program in full, and lists the
crates and packages it depends on directly. The notices of every crate and package, those
they depend on in turn included, are made for the first release.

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
in full under Abseil, above:

${MODELS.map(([name, repository]) => `- ${name}: huggingface.co/${repository}`).join("\n")}

They are run by rten, in Rust, so no other program is shipped to run them.

## Hanken Grotesk

The interface is set in Hanken Grotesk, which travels inside it, and so are the PDFs Grev
makes, from the face's variable fonts built into the program. It is under the SIL Open Font
License 1.1:

${fence(typeface)}

## Typst, and the data it carries

Grev sets PDFs with Typst (typst.app), under the Apache License 2.0, whose text is given in full
under Abseil, above. Typst carries data inside every program that has it, which cannot be left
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

## Crates

The Rust crates Grev depends on directly, outside the project itself:

${table(crates())}

## Packages

The packages the interface depends on directly:

${table(packages())}
`;

writeFileSync(join(root, "THIRD-PARTY-NOTICES.md"), notices);
console.log(`Wrote THIRD-PARTY-NOTICES.md: ${parts.length} licences that come with PDFium.`);
