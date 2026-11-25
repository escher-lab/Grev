// Times the investments' answers from the engine itself, over the development server: the
// holdings and every lot, worked out after a change and then again, a trade's preview and
// its saving, the register of an account holding a security, and the prices.
//
//   1. books sample <dir> --spread --years 10 --transactions 85000 --investments --securities 60
//   2. books serve <dir> --port 4329          an optimized build of the command line
//   3. node tools/perf/measure-investments.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer. A trade entered
// to be timed is undone again, so the book is left as it was.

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

/** A change that touches no security, made and undone, so the lots are worked out afresh. */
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

// Saved as the drawer saves it: once its preview has been shown. Each is undone again.
const saving = [];
const after = [];
for (let run = 0; run < 3; run++) {
  await query({ type: "tradePreview", trade: buy });
  saving.push((await dispatch({ type: "enterTrade", ...buy })).ms);
  after.push((await query({ type: "holdings" })).ms);
  await dispatch({ type: "undo" });
}
timings.saveATrade = saving;
timings.holdingsAfterATrade = after;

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

console.log(
  JSON.stringify(
    { book: { accounts: chart.accounts.length, securityAccounts: holders.length }, timings },
    null,
    2,
  ),
);
