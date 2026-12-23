// Fetches the native files Grev loads at run time, each from a pinned release and checked
// against its SHA-256 before it is used: PDFium, which reads PDFs, and PaddleOCR's models,
// which recognise the text in photos and scans.
//
//   node tools/native/fetch.mjs
//
// The files go into Cargo's target folder, outside the project: each download under
// native/downloads, what is taken from it under native/lib (with licences under
// native/licenses), and a copy beside the built programs in debug, release and
// desktop/release, which is where the reading helper looks. A download already made is
// checked again and reused.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { gunzipSync } from "node:zlib";

// PDFium as built by github.com/bblanchon/pdfium-binaries (BSD-3-Clause, some parts
// Apache-2.0; the build scripts are MIT). This is the release whose interface pdfium-render
// 0.9.5 names as its newest, so the two agree on every function.
const PDFIUM_RELEASE = "chromium/8125";
const PDFIUM = {
  "win32-x64": {
    archive: "pdfium-win-x64.tgz",
    sha256: "9a964261760cff52570aabf038ab346d3a5034dd8b30d0d5fe8861235d356b8b",
    library: "bin/pdfium.dll",
  },
  "win32-arm64": {
    archive: "pdfium-win-arm64.tgz",
    sha256: "d394ba61991fb53f4d87f70988035f337d9e73f2bd2c3c1b966df8c43fcabb05",
    library: "bin/pdfium.dll",
  },
  "darwin-arm64": {
    archive: "pdfium-mac-arm64.tgz",
    sha256: "4939bd935ac83ddc09a3a4f038bc43a19cea1660316a3667f26cb07a070e139d",
    library: "lib/libpdfium.dylib",
  },
  "darwin-x64": {
    archive: "pdfium-mac-x64.tgz",
    sha256: "8a5193535b80c7215d8932f6647ae5097465b6dba2811602c21e120c2af112b0",
    library: "lib/libpdfium.dylib",
  },
  "linux-x64": {
    archive: "pdfium-linux-x64.tgz",
    sha256: "e1c3ce6e270cb5e0c20816b379ad9f2c1309972697c505f508de92bf5e7d6659",
    library: "lib/libpdfium.so",
  },
  "linux-arm64": {
    archive: "pdfium-linux-arm64.tgz",
    sha256: "8b8818f2ec57d1b213d952ca6d7f0ffeca9d0110487d0e20ad83ba918bc92efa",
    library: "lib/libpdfium.so",
  },
};

const system = `${process.platform}-${process.arch}`;

function targetFolder() {
  const metadata = execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  return JSON.parse(metadata).target_directory;
}

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

// Downloads a file once, and refuses it, deleting it, if it is not exactly the file pinned.
async function download(url, path, expected) {
  if (existsSync(path)) {
    const bytes = readFileSync(path);
    if (sha256(bytes) === expected) {
      return bytes;
    }
    rmSync(path);
  }
  console.log(`Downloading ${url}`);
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`${url} answered ${response.status} ${response.statusText}.`);
  }
  const bytes = Buffer.from(await response.arrayBuffer());
  const found = sha256(bytes);
  if (found !== expected) {
    throw new Error(`${url} is not the file pinned: its SHA-256 is ${found}, not ${expected}.`);
  }
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, bytes);
  return bytes;
}

// The files in a gzipped tar archive, by name. Reads the plain, GNU long-name and pax forms.
function untar(gzipped) {
  const archive = gunzipSync(gzipped);
  const files = new Map();
  let offset = 0;
  let longName = null;
  while (offset + 512 <= archive.length) {
    const header = archive.subarray(offset, offset + 512);
    if (header.every((byte) => byte === 0)) {
      break;
    }
    const field = (start, length) =>
      header
        .subarray(start, start + length)
        .toString("latin1")
        .replace(/\0[\s\S]*$/, "");
    const size = Number.parseInt(field(124, 12).trim() || "0", 8);
    const type = field(156, 1) || "0";
    const body = archive.subarray(offset + 512, offset + 512 + size);
    offset += 512 + Math.ceil(size / 512) * 512;
    if (type === "L") {
      longName = body.toString("utf8").replace(/\0[\s\S]*$/, "");
    } else if (type === "x") {
      longName = /\d+ path=([^\n]*)\n/.exec(body.toString("utf8"))?.[1] ?? longName;
    } else if (type === "0") {
      const prefix = field(345, 155);
      const name = longName ?? (prefix ? `${prefix}/${field(0, 100)}` : field(0, 100));
      files.set(name.replace(/^\.\//, ""), body);
      longName = null;
    } else {
      longName = null;
    }
  }
  return files;
}

async function fetchPdfium(native, programs) {
  const pinned = PDFIUM[system];
  if (!pinned) {
    throw new Error(`There is no PDFium pinned for ${system}.`);
  }
  const url = `https://github.com/bblanchon/pdfium-binaries/releases/download/${encodeURIComponent(
    PDFIUM_RELEASE,
  )}/${pinned.archive}`;
  const archive = await download(url, join(native, "downloads", pinned.archive), pinned.sha256);
  const files = untar(archive);

  const library = files.get(pinned.library);
  if (!library) {
    throw new Error(`${pinned.archive} has no ${pinned.library}.`);
  }
  const name = pinned.library.split("/").pop();
  const kept = join(native, "lib", name);
  mkdirSync(dirname(kept), { recursive: true });
  writeFileSync(kept, library);
  for (const folder of programs) {
    mkdirSync(folder, { recursive: true });
    copyFileSync(kept, join(folder, name));
  }

  // PDFium's own licence and those of the libraries built into it, for the notices.
  for (const [path, bytes] of files) {
    if (path === "LICENSE" || path.startsWith("licenses/")) {
      const licence = join(native, "licenses", "pdfium", path);
      mkdirSync(dirname(licence), { recursive: true });
      writeFileSync(licence, bytes);
    }
  }
  console.log(`PDFium ${PDFIUM_RELEASE} (${pinned.archive}): ${name} is in place.`);
}

// PaddleOCR's PP-OCRv5 mobile models (Apache-2.0) as PaddlePaddle publishes them in ONNX form
// on Hugging Face, each at a pinned commit: one finds the lines of text in a picture, the
// other reads Latin script, which covers English, German, French and the other languages
// written in it. Each model's YAML file holds its settings, and the reader's its alphabet.
const PADDLE = [
  {
    repository: "PaddlePaddle/PP-OCRv5_mobile_det_onnx",
    commit: "e6f4fa85f00e168c862bc462aebca69eef9b3d3d",
    files: [
      {
        name: "inference.onnx",
        as: "paddle-det.onnx",
        sha256: "a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d",
      },
      {
        name: "inference.yml",
        as: "paddle-det.yml",
        sha256: "98069072e1b6b37d727fd9d9f11725faa46d6ea0de012f2ed26caea011c37699",
      },
    ],
  },
  {
    repository: "PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx",
    commit: "89d3a50e2c27e2e7cceeab0e944c25c807d5db4f",
    files: [
      {
        name: "inference.onnx",
        as: "paddle-latin-rec.onnx",
        sha256: "7888113072263cb471b93f66dd5e2ad70548dc526fa1ace760d0d973dd121498",
      },
      {
        name: "inference.yml",
        as: "paddle-latin-rec.yml",
        sha256: "0bbe984570f597af3638e50bdf2e8276f3ab26a61966096538b3b0d1849f5c84",
      },
    ],
  },
];

async function fetchPaddle(native, programs) {
  for (const model of PADDLE) {
    for (const file of model.files) {
      const url = `https://huggingface.co/${model.repository}/resolve/${model.commit}/${file.name}`;
      const bytes = await download(url, join(native, "downloads", file.as), file.sha256);
      const kept = join(native, "lib", "ocr", file.as);
      mkdirSync(dirname(kept), { recursive: true });
      writeFileSync(kept, bytes);
      for (const folder of programs) {
        mkdirSync(join(folder, "ocr"), { recursive: true });
        copyFileSync(kept, join(folder, "ocr", file.as));
      }
    }
  }
  console.log("PaddleOCR's PP-OCRv5 mobile models are in place.");
}

const target = targetFolder();
const native = join(target, "native");
const programs = ["debug", "release", "desktop/release"].map((folder) => join(target, folder));
await fetchPdfium(native, programs);
await fetchPaddle(native, programs);
console.log(`Native files are in ${native}.`);
