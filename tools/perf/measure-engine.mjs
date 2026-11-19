// Times the register's answers from the engine itself, over the development server: the
// first page, any later page of 200 rows, a save and the register catching up, filters
// over every transaction, and autocomplete. The save is undone at the end.
//
//   1. books sample <dir>                      a book of 100,000 transactions
//   2. books serve <dir> --port 4329           an optimized build of the command line
//   3. node tools/perf/measure-engine.mjs [port]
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

const register = (offset, filter = "") =>
  call("/query", { type: "register", account: "Assets:Checking", filter, offset, limit: 200 });

const report = {};
report.firstPage = (await register(99_800)).ms;
report.pages = [];
for (const offset of [0, 25_000, 50_000, 75_000, 99_800]) {
  report.pages.push((await register(offset)).ms);
}

const saved = await call("/dispatch", {
  type: "postTransaction",
  date: new Date().toISOString().slice(0, 10),
  description: "Measured shop",
  splits: [
    { account: "Expenses:Groceries", quantity: "12.34" },
    { account: "Assets:Checking", quantity: "-12.34" },
  ],
});
report.save = saved.ms;
report.catchUp = (await register(99_800)).ms;

// The first time each filter is asked for, and twice more.
report.filters = {};
for (const filter of ["amount>50", "groceries", "account:groceries", "state:cleared"]) {
  const runs = [];
  for (let run = 0; run < 3; run++) {
    runs.push((await register(0, filter)).ms);
  }
  report.filters[filter] = runs;
}

report.suggest = {};
for (const text of ["W", "We", "Weekly", "D", "Den"]) {
  report.suggest[text] = (
    await call("/query", { type: "suggest", text, account: "Assets:Checking", limit: 8 })
  ).ms;
}

await call("/dispatch", { type: "undo" });
console.log(JSON.stringify(report, null, 2));
