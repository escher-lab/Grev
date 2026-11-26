// Times statements in one currency from the engine itself, over the development server: the
// balance sheet, the trial balance, the income statement over a year and over ten, the cash
// flow over a year, the Overview, the Accounts screen, an exploration over a year, the
// Investments screen, and the register of an account in another currency shown in the book's.
// Each is asked for first after a change that touches no account, then three times more.
//
//   1. books sample <dir> --spread --years 10 --transactions 85000 --investments --securities 60
//   2. books serve <dir> --port 4329          an optimized build of the command line
//   3. node tools/perf/measure-converted.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer. The change made to
// be timed after is undone again, so the book is left as it was.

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

const query = (body) => call("/query", body);
const dispatch = (body) => call("/dispatch", body);

/** A change that touches no account, made and undone, so nothing kept is current. */
async function touchTheBook() {
  await dispatch({ type: "setYearStart", yearStart: "01-02" });
  await dispatch({ type: "undo" });
}

/** The first answer after a change, then three more. */
async function timed(body) {
  await touchTheBook();
  const first = (await query(body)).ms;
  const later = [];
  for (let run = 0; run < 3; run++) {
    later.push((await query(body)).ms);
  }
  return { first, later };
}

const today = new Date().toISOString().slice(0, 10);
const year = today.slice(0, 4);
const report = (name, options = {}) => ({
  type: "report",
  report: name,
  by: "one",
  compare: "nothing",
  zero: false,
  filter: "",
  cash: [],
  sales: [],
  purchases: [],
  tax: [],
  lines: [],
  today,
  ...options,
});

const { answer: chart } = await query({ type: "accounts" });
const euros = chart.accounts.find(
  (account) => account.commodity.code === "EUR" && account.kind === "asset",
);

const timings = {};
timings.balanceSheet = await timed(report("balance-sheet"));
timings.trialBalance = await timed(report("trial-balance"));
timings.incomeStatementYear = await timed(report("income-statement", { preset: "this_year" }));
timings.incomeStatementTenYears = await timed(
  report("income-statement", { from: `${Number(year) - 10}-01-01`, to: today }),
);
timings.cashFlowYear = await timed(report("cash-flow", { preset: "this_year" }));
timings.overview = await timed({ type: "overview", today });
timings.accounts = await timed({ type: "accounts" });
timings.exploreYear = await timed({
  type: "explore",
  rows: ["account:2"],
  columns: "month",
  measure: "total",
  accounts: [],
  filter: "",
  own: false,
  today,
});
timings.investments = await timed({ type: "investments", showSold: false });
if (euros) {
  timings.euroRegisterInDollars = await timed({
    type: "register",
    account: euros.id,
    filter: "",
    offset: 0,
    limit: 200,
    subaccounts: false,
    with: [],
    currency: chart.baseCurrency.code,
  });
}

const { answer: sheet } = await query(report("balance-sheet"));
timings.converted = sheet.notes.converted.map((commodity) => commodity.code);
timings.leftOut = sheet.notes.leftOut.map((left) => `${left.commodity.code}:${left.accounts}`);
timings.difference = sheet.rows.find((row) => row.kind === "check")?.figures[0];

console.log(JSON.stringify(timings, null, 2));
