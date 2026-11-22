// Times the reports' answers from the engine itself, over the development server: each
// standard statement, statements by month and compared, filtered statements over a year and
// over the whole history, and the register of Expenses with every account below it.
//
//   1. books sample <dir> --spread            a household book of about 100,000 transactions
//   2. books serve <dir> --port 4329          an optimized build of the command line
//   3. node tools/perf/measure-reports.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer: the first time
// each is asked for, and twice more.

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

async function thrice(body) {
  const runs = [];
  for (let run = 0; run < 3; run++) {
    runs.push((await call("/query", body)).ms);
  }
  return runs;
}

const report = (name, options = {}) => ({
  type: "report",
  report: name,
  by: "one",
  compare: "nothing",
  zero: false,
  filter: "",
  cash: [],
  ...options,
});

const today = new Date().toISOString().slice(0, 10);
const year = Number(today.slice(0, 4));
const timings = {};

timings.statements = {};
for (const name of ["balance-sheet", "income-statement", "cash-flow", "trial-balance", "budget"]) {
  timings.statements[name] = await thrice(report(name));
}

timings.byMonthTwoYears = await thrice(
  report("income-statement", {
    from: `${year - 1}-01-01`,
    to: `${year}-12-31`,
    by: "month",
  }),
);
timings.balanceByMonth = await thrice(
  report("balance-sheet", { preset: "this_year", by: "month" }),
);
timings.compared = await thrice(
  report("income-statement", { preset: "last_year", compare: "year" }),
);

timings.filtered = {};
for (const filter of ["grocer", "amount>100", "state:cleared"]) {
  timings.filtered[`a year: ${filter}`] = await thrice(
    report("income-statement", { preset: "last_year", filter }),
  );
  timings.filtered[`the whole history: ${filter}`] = await thrice(
    report("income-statement", { from: "2000-01-01", to: today, filter }),
  );
}

// The register of a whole tree: Expenses holds nearly every transaction.
const expenses = (offset) => ({
  type: "register",
  account: "Expenses",
  filter: "",
  offset,
  limit: 200,
  subaccounts: true,
  with: [],
});
const first = await call("/query", expenses(0));
timings.expensesRegister = { first: first.ms, rows: first.answer.matchCount, pages: [] };
const last = Math.max(0, first.answer.matchCount - 200);
for (const offset of [0, Math.floor(last / 2), last]) {
  timings.expensesRegister.pages.push((await call("/query", expenses(offset))).ms);
}

console.log(JSON.stringify(timings, null, 2));
