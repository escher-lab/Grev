// Times moving a big book to another folder, over the development server: the whole of a move until
// the book is open in its new place, what a save and a page take meanwhile, and what the screens ask
// about places. Each folder that the book leaves stays, with a whole book in it: give it a copy of
// the book, and folders, that can be thrown away.
//
//   1. grev sample <dir>                      a book of 100,000 transactions
//   2. grev serve <dir> --port 4329 --pick <folder> --pick <another> --pick <folder>
//                                             an optimized build of the command line, with a folder
//                                             for each move
//   3. node tools/perf/measure-move.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer: how many there were,
// the first of them, then the least, the middle one and the most.

const base = `http://127.0.0.1:${process.argv[2] ?? "4329"}/api`;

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
const page = () =>
  call("/query", {
    type: "register",
    account: "Assets:Checking",
    filter: "",
    offset: 99_800,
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

await page();
for (let run = 0; run < 25; run++) {
  note("where the book is", (await call("/whereabouts")).ms);
  note("the books opened lately", (await call("/recent")).ms);
  note("where a new book goes", (await call("/new/place", { moving: false })).ms);
}

// The server answers with one folder after another, and then with the last one again, where the
// book is by then: that is refused.
const next = (first) =>
  call("/new/choose", { moving: true }).then(
    ({ answer }) => answer?.folder ?? null,
    (refused) => {
      if (first) {
        throw refused;
      }
      return null;
    },
  );
let folder = await next(true);
if (folder === null) {
  throw new Error("start the server with --pick and a folder for the book to go to");
}
while (folder !== null) {
  let done = false;
  const move = call("/move", { folder }).finally(() => {
    done = true;
  });
  // The move is under way before the first of these. The one that is asked for as the book itself
  // goes waits until it is open again.
  await wait(30);
  while (!done) {
    note("a save, while the book is moved", (await save()).ms);
    note("a page after it, while the book is moved", (await page()).ms);
    await wait(20);
  }
  note("a move", (await move).ms);
  folder = await next(false);
}

const tenths = (ms) => Math.round(ms * 10) / 10;
const report = {};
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
