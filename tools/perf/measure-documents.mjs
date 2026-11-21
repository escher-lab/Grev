// Times the documents' answers from the engine itself, over the development server: the list
// with every proposal worked out, later answers, a search, one document's review and its first
// page, the keeping periods and the room documents take, and adding a 2 MB file, then the list
// catching up. The file added is undone and removed for good at the end, so the book keeps only
// that step in its history.
//
//   1. books sample <dir>                                  a book of 100,000 transactions
//   2. books sample-documents <receipts> --book <dir> --count 1000
//      books add-document <dir> --wait <receipts>/*.pdf    in batches of a hundred or so
//   3. books serve <dir> --port 4329                       an optimized build of the command line
//   4. node tools/perf/measure-documents.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer.

const base = `http://127.0.0.1:${process.argv[2] ?? "4329"}/api`;

async function call(path, body) {
  const started = performance.now();
  const response = await fetch(`${base}${path}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const answer = await response.json();
  if (!response.ok) {
    throw new Error(JSON.stringify(answer));
  }
  return { ms: Math.round((performance.now() - started) * 10) / 10, answer };
}

const list = (filter = "") =>
  call("/query", {
    type: "documents",
    filter,
    state: "waiting",
    offset: 0,
    limit: 200,
    locale: "en-US",
  });

const report = {};
const first = await list();
report.listFirst = first.ms;
report.waiting = first.answer.waiting;
report.listLater = [];
for (let run = 0; run < 5; run++) {
  report.listLater.push((await list()).ms);
}

report.search = {};
for (const filter of ["total", "groc", "supplier:market", "amount>50 linked:no"]) {
  const runs = [];
  for (let run = 0; run < 3; run++) {
    runs.push((await list(filter)).ms);
  }
  report.search[filter] = runs;
}

const id = first.answer.rows[0].id;
report.review = (await call("/query", { type: "documentReview", id, locale: "en-US" })).ms;
report.page = (await call("/query", { type: "documentPage", id, page: 1 })).ms;
report.keeping = (await call("/query", { type: "keeping" })).ms;
report.documentSpace = (await call("/query", { type: "documentSpace" })).ms;
report.looseOriginals = (await call("/query", { type: "looseOriginals" })).ms;

// A made-up file of 2 MB that starts as a PDF does, so that it is kept as one. It cannot be
// read, which is no matter here.
const bytes = new Uint8Array(2 * 1024 * 1024);
for (let at = 0; at < bytes.length; at += 65_536) {
  crypto.getRandomValues(bytes.subarray(at, Math.min(at + 65_536, bytes.length)));
}
bytes.set(new TextEncoder().encode("%PDF-1.4\n"));
const content = Buffer.from(bytes).toString("base64");
const added = await call("/dispatch", {
  type: "addDocuments",
  origin: "added",
  files: [{ fileName: "measured.pdf", content }],
});
report.addTwoMegabytes = added.ms;
report.listAfterAdding = (await list()).ms;

await call("/dispatch", { type: "undo" });
const hash = (await call("/query", { type: "looseOriginals" })).answer.originals.find(
  (original) => original.fileName === "measured.pdf",
)?.hash;
if (hash) {
  await call("/dispatch", { type: "removeOriginals", hashes: [hash] });
}
console.log(JSON.stringify(report, null, 2));
