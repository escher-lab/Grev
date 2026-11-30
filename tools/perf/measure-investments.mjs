// Times the investments' answers from the engine itself, over the development server: the
// holdings and every lot, worked out after a change and then again, a trade's preview and
// its saving, a split's and a merger's preview, the register of an account holding a
// security, the prices, the Investments screen, a security's page, the returns, and the six
// investment reports.
//
//   1. books sample <dir> --spread --years 10 --transactions 85000 --investments --securities 60
//   2. books serve <dir> --port 4329          an optimized build of the command line
//   3. node tools/perf/measure-investments.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer. A trade entered
// to be timed is undone again, so the book is left as it was. Start the server afresh before
// each run: the first answer is the one that works the lots out from the whole book, and
// later changes only read again the transactions they touched.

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

async function thrice(body) {
  const runs = [];
  for (let run = 0; run < 3; run++) {
    runs.push((await query(body)).ms);
  }
  return runs;
}

/** A change that touches no security, made and undone: the lots are kept up, not read again. */
async function touchTheBook() {
  await dispatch({ type: "setYearStart", yearStart: "01-02" });
  await dispatch({ type: "undo" });
}

const today = new Date().toISOString().slice(0, 10);
const { answer: chart } = await query({ type: "accounts" });
const holders = chart.accounts.filter(
  (account) => account.commodity.kind !== "currency" && account.path.includes(":Brokerage:"),
);
const shares = holders[0];
const cash = chart.accounts.find((account) => account.path.endsWith("Brokerage cash"));
if (!shares || !cash) {
  throw new Error("The book has no brokerage: make it with --investments.");
}

const timings = {};

// The lots of every account, worked out after a change, then kept.
// The lots of every account, worked out from the whole book on the first answer, then kept.
timings.holdingsFirst = (await query({ type: "holdings" })).ms;
await touchTheBook();
timings.holdingsAfterAChange = (await query({ type: "holdings" })).ms;
timings.holdingsLater = await thrice({ type: "holdings" });
await touchTheBook();
timings.lotsAfterAChange = (await query({ type: "lots" })).ms;
timings.lotsLater = await thrice({ type: "lots" });
timings.lotsOfOneAccount = await thrice({ type: "lots", account: shares.id });

const buy = {
  kind: "buy",
  date: today,
  account: shares.id,
  shares: "1",
  price: "100",
  cash: cash.id,
  lots: [],
};
timings.previewBuy = await thrice({ type: "tradePreview", trade: buy });
const { answer: held } = await query({ type: "holdings" });
const holding = held.holdings.find((found) => found.account.id === shares.id);
const sell = { ...buy, kind: "sell", shares: holding ? "1" : "0" };
timings.previewSell = await thrice({ type: "tradePreview", trade: sell });

// Corporate actions: a split, and a merger into another security's account.
const split = {
  kind: "split",
  date: today,
  account: shares.id,
  ratioNew: "2",
  ratioOld: "1",
  lots: [],
};
timings.previewSplit = await thrice({ type: "tradePreview", trade: split });
const other = holders.find((account) => account.commodity.id !== shares.commodity.id);
if (other) {
  const merger = {
    kind: "merger",
    date: today,
    account: shares.id,
    toAccount: other.id,
    shares: "10",
    lots: [],
  };
  timings.previewMerger = await thrice({ type: "tradePreview", trade: merger });
}

// Saved as the drawer saves it: once its preview has been shown. Each is undone again.
const saving = [];
const after = [];
const screenAfter = [];
for (let run = 0; run < 3; run++) {
  await query({ type: "tradePreview", trade: buy });
  saving.push((await dispatch({ type: "enterTrade", ...buy })).ms);
  after.push((await query({ type: "holdings" })).ms);
  screenAfter.push((await query({ type: "investments", showSold: false })).ms);
  await dispatch({ type: "undo" });
}
timings.saveATrade = saving;
timings.holdingsAfterATrade = after;
timings.investmentsAfterATrade = screenAfter;

// The Investments screen after a change to the book's settings, which means working the lots
// out afresh, then while nothing changes.
await touchTheBook();
timings.investmentsAfterAChange = (await query({ type: "investments", showSold: false })).ms;
timings.investmentsLater = await thrice({ type: "investments", showSold: false });
timings.securityPage = await thrice({ type: "securityPage", security: shares.commodity.id });
timings.performanceOfOne = await thrice({ type: "performance", security: shares.commodity.id });
timings.performanceOfAll = await thrice({ type: "performance" });

timings.registerOfShares = await thrice({
  type: "register",
  account: shares.id,
  filter: "",
  offset: 0,
  limit: 200,
  subaccounts: false,
  with: [],
});
timings.investmentSettings = await thrice({ type: "investmentSettings" });
timings.securities = await thrice({ type: "securities" });
timings.priceList = await thrice({ type: "priceList" });
timings.priceHistoryOfOne = await thrice({ type: "priceHistory", commodity: shares.commodity.id });

// The investment reports, each while nothing changes: the portfolio over this year, every lot,
// last year's realized gains, ten years of one security's prices, one holding's cost basis
// history, and every holding's performance.
const report = (kind, more = {}) => ({
  type: "investmentReport",
  report: kind,
  sold: false,
  untaxed: false,
  ...more,
});
const year = Number(today.slice(0, 4));
timings.reportPortfolio = await thrice(report("portfolio"));
timings.reportLots = await thrice(report("lots"));
timings.reportGainsOfAYear = await thrice(report("realized-gains", { year: year - 1 }));
timings.reportPriceHistoryTenYears = await thrice(
  report("price-history", { security: shares.commodity.id, from: `${year - 10}-01-01` }),
);
timings.reportCostBasis = await thrice(report("cost-basis", { account: shares.id }));
timings.reportPerformance = await thrice(report("performance"));

console.log(
  JSON.stringify(
    { book: { accounts: chart.accounts.length, securityAccounts: holders.length }, timings },
    null,
    2,
  ),
);
