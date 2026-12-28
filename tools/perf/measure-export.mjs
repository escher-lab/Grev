// Times taking everything out of a big book, over the development server: the whole of it, what a save
// and a page take meanwhile, and how soon it ends when it is stopped. The new folders stay where they
// are made, and what is saved meanwhile stays in the book: give it a copy of the book, and a folder,
// that can be thrown away.
//
//   1. grev sample <dir>                      a book of 100,000 transactions
//   2. grev serve <dir> --port 4329 --pick <folder>
//                                             an optimized build of the command line, with the folder
//                                             that the new ones are made in
//   3. node tools/perf/measure-export.mjs [port]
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
const middle = (all) => [...all].sort((a, b) => a - b)[Math.floor(all.length / 2)];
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

const folder = (await call("/export/choose", {})).answer;
if (folder === null) {
  throw new Error("start the server with --pick and a folder for what is taken out");
}
const takeOut = () => call("/export", { folder });

await page();
for (let run = 0; run < 40; run++) {
  note("a save", (await save()).ms);
  note("a page after it", (await page()).ms);
  await wait(20);
}
const whole = "taking everything out";
for (let run = 0; run < TIMES; run++) {
  note(whole, (await takeOut()).ms);
}
for (let run = 0; run < TIMES; run++) {
  let done = false;
  const taking = takeOut().finally(() => {
    done = true;
  });
  // It is under way before the first of these.
  await wait(30);
  while (!done) {
    note(`a save, while ${whole}`, (await save()).ms);
    note(`a page after it, while ${whole}`, (await page()).ms);
    await wait(20);
  }
  note(`${whole}, with saves meanwhile`, (await taking).ms);
}
for (const share of [0.1, 0.3, 0.5, 0.7]) {
  const taking = takeOut();
  await wait(middle(timed[whole]) * share);
  note("stopping it", (await call("/export/stop", {})).ms);
  if ((await taking).answer !== null) {
    throw new Error("it was done before it was stopped");
  }
}

const tenths = (ms) => Math.round(ms * 10) / 10;
const report = {};
for (const [what, all] of Object.entries(timed)) {
  const sorted = [...all].sort((a, b) => a - b).map(tenths);
  report[what] = {
    times: all.length,
    first: tenths(all[0]),
    least: sorted[0],
    middle: tenths(middle(all)),
    most: sorted[sorted.length - 1],
  };
}
console.log(JSON.stringify(report, null, 2));
