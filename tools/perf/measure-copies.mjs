// Times the copies of a big book, over the development server: making one, what that does to the
// saves and the pages asked for meanwhile, the list of copies, a check of the book beside the
// rest, and going back to a copy. The book ends as it began, but its folder is left with copies in
// it, up to 2 GB of them: give it a copy of the book that can be thrown away.
//
//   1. grev sample <dir>                      a book of 100,000 transactions
//   2. grev serve <dir> --port 4329           an optimized build of the command line
//   3. node tools/perf/measure-copies.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer: how many there were,
// the first of them, then the least, the middle one and the most.

const base = `http://127.0.0.1:${process.argv[2] ?? "4329"}/api`;
const TIMES = 5;

async function call(path, body) {
  const started = performance.now();
  const response = await fetch(`${base}${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const answer = await response.json();
  if (!response.ok) {
    throw new Error(JSON.stringify(answer));
  }
  return { ms: performance.now() - started, answer };
}

const timed = {};
function note(what, ms) {
  timed[what] ??= [];
  timed[what].push(ms);
}

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const page = (offset = 99_800) =>
  call("/query", {
    type: "register",
    account: "Assets:Checking",
    filter: "",
    offset,
    limit: 200,
  });
const save = () =>
  call("/dispatch", {
    type: "postTransaction",
    date: new Date().toISOString().slice(0, 10),
    description: "Measured shop",
    splits: [
      { account: "Expenses:Groceries", quantity: "12.34" },
      { account: "Assets:Checking", quantity: "-12.34" },
    ],
  });

/** Saves, and reads a page after each save, for as long as something else goes on. */
async function meanwhile(what, going) {
  let done = false;
  const other = going().finally(() => {
    done = true;
  });
  // The other call is under way before the first of these.
  await wait(30);
  while (!done) {
    note(`a save, while ${what}`, (await save()).ms);
    note(`a page after it, while ${what}`, (await page()).ms);
    await wait(20);
  }
  return other;
}

/** A copy's name holds the second it was made in, so that two are never made in the same one. */
async function copy() {
  await wait(1_100);
  return call("/backups/make", {});
}

await page();
const first = (await copy()).answer.copies[0];

for (let run = 0; run < 40; run++) {
  note("a save", (await save()).ms);
  note("a page after it", (await page()).ms);
  await wait(20);
}
for (let run = 0; run < TIMES; run++) {
  note("a copy", (await copy()).ms);
}
await wait(1_100);
for (let run = 0; run < TIMES; run++) {
  const made = await meanwhile("a copy is made", copy);
  note("a copy, with saves meanwhile", made.ms);
}
let listed;
for (let run = 0; run < TIMES; run++) {
  listed = await call("/backups");
  note("the list of copies", listed.ms);
}

for (let run = 0; run < 3; run++) {
  note("a check of the whole book", (await call("/check", {})).ms);
}
await meanwhile("the book is checked", () => call("/check", {}));

// Back to the copy made first, and then to the one that going back made of the book as it was.
let to = first.name;
for (let run = 0; run < 4; run++) {
  await wait(1_100);
  const back = call("/backups/go-back", { name: to });
  await wait(30);
  note("a page asked for while going back", (await page()).ms);
  const { ms, answer } = await back;
  note("going back to a copy", ms);
  to = run % 2 === 0 ? answer.kept.name : first.name;
}
// It ends at the copy made first, where everything measured here is undone.
await wait(1_100);
await call("/backups/go-back", { name: first.name });

const tenths = (ms) => Math.round(ms * 10) / 10;
const report = {
  copies: listed.answer.copies.length,
  megabytesEach: Math.round(listed.answer.copies[0].kilobytes / 1000),
};
for (const [what, all] of Object.entries(timed)) {
  const sorted = [...all].sort((a, b) => a - b).map(tenths);
  report[what] = {
    times: all.length,
    first: tenths(all[0]),
    least: sorted[0],
    middle: sorted[Math.floor(sorted.length / 2)],
    most: sorted[sorted.length - 1],
  };
}
console.log(JSON.stringify(report, null, 2));
