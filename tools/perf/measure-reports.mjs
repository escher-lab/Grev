// Times the reports' answers from the engine itself, over the development server: the
// Overview, each standard statement, statements by month and compared, filtered statements
// over a year and over the whole history, explorations over a year and over the whole
// history, the register of Expenses with every account below it, sales tax, tax lines and the
// reconciliation report, and statements made into PDFs, workbooks and CSV files.
//
//   1. books sample <dir> --spread            a household book of about 100,000 transactions
//   2. books serve <dir> --port 4329          an optimized build of the command line
//   3. node tools/perf/measure-reports.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer: the first time
// each is asked for, and twice more. Last, it makes statements into files of each kind.

import { inflateSync } from "node:zlib";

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

timings.overview = await thrice({ type: "overview" });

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

// The Explorer: spending by category and month; every account by the other account; by
// description, under a filter; each over a year and over the whole history.
const explore = (options) => ({
  type: "explore",
  measure: "total",
  accounts: [],
  filter: "",
  ...options,
});
const explorations = {
  "spending by category, month by month": {
    rows: ["account:2"],
    columns: "month",
    accounts: ["Expenses"],
  },
  "every account by the other account": { rows: ["account", "other"] },
  "spending by description, amount>50": {
    rows: ["description"],
    accounts: ["Expenses"],
    filter: "amount>50",
  },
};
timings.explore = {};
for (const [name, options] of Object.entries(explorations)) {
  timings.explore[`a year: ${name}`] = await thrice(explore({ ...options, preset: "last_year" }));
  // The whole history has too many months for columns; it is read by year.
  const whole = options.columns === "month" ? { ...options, columns: "year" } : options;
  timings.explore[`the whole history: ${name}`] = await thrice(
    explore({ ...whole, from: "2000-01-01", to: today }),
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

// Reconciliation and tax: sales tax with its accounts found from the book, by quarter over a
// year, by month over two years and by year over eight; tax lines over a year, one adding up
// all income and one all spending; and the reconciliation report, of the latest
// reconciliation and of the first, whose later ones are most of the account's history.
timings.salesTax = {
  "a year by quarter": await thrice(report("sales-tax", { preset: "last_year", by: "quarter" })),
  "two years by month": await thrice(
    report("sales-tax", { from: `${year - 1}-01-01`, to: `${year}-12-31`, by: "month" }),
  ),
  "eight years by year": await thrice(
    report("sales-tax", { from: `${year - 7}-01-01`, to: today, by: "year" }),
  ),
};
timings.taxLines = await thrice(
  report("tax-lines", {
    preset: "last_year",
    lines: [
      { name: "Income", accounts: ["Income"] },
      { name: "Spending", accounts: ["Expenses"] },
    ],
  }),
);
const reconciled = (await call("/query", { type: "reconciliationReport" })).answer;
const oldest = reconciled.reconciliations.at(-1);
timings.reconciliation = {
  reconciliations: reconciled.reconciliations.length,
  latest: await thrice({ type: "reconciliationReport" }),
  first: await thrice({ type: "reconciliationReport", reconciliation: oldest.id }),
};

// Files: a statement made into a PDF, a workbook and a CSV file. The printed form is put
// together here plainly, as the interface puts it together in its own words.
function printed(view) {
  const cell = (text) => ({ text, negative: false, amount: null, date: null });
  return {
    title: view.report,
    lines: [`${view.from ?? ""} ${view.to}`],
    columns: [
      { head: "Account", group: null, kind: "text" },
      ...view.columns.map((column) => ({ head: column.to, group: null, kind: "figure" })),
    ],
    rows: view.rows.map((row) => ({
      style: row.kind === "account" ? (row.hasChildren ? "group" : "plain") : row.kind,
      depth: row.depth,
      account: row.account?.path ?? null,
      cells: [
        cell(row.account?.path.split(":").pop() ?? row.key),
        ...view.columns.map((_, index) => {
          const figure = row.figures[index];
          return figure == null
            ? cell("")
            : {
                text: figure,
                negative: figure.startsWith("-"),
                amount: { value: figure, places: 2, unit: null },
                date: null,
              };
        }),
      ],
    })),
    notes: [],
    footer: "Page {page} of {pages}",
    paper: "a4",
  };
}

/** How many pages a PDF has, counted in its compressed streams too. */
function pageCount(pdf) {
  let text = pdf.toString("latin1");
  for (const match of pdf.toString("latin1").matchAll(/stream\r?\n/g)) {
    const start = match.index + match[0].length;
    const end = pdf.indexOf("endstream", start);
    try {
      text += inflateSync(pdf.subarray(start, end)).toString("latin1");
    } catch {
      // Not a compressed stream.
    }
  }
  return (text.match(/\/Type\s*\/Page(?![s\w])/g) ?? []).length;
}

timings.files = {};
for (const [name, options] of [
  ["balance-sheet", {}],
  ["income-statement", { preset: "last_year" }],
  ["income-statement by month", { preset: "last_year", by: "month" }],
]) {
  const view = (await call("/query", report(name.split(" ")[0], options))).answer;
  for (const format of ["pdf", "xlsx", "csv"]) {
    const runs = [];
    let made;
    for (let run = 0; run < 3; run++) {
      const answer = await call("/query", {
        type: "reportFile",
        format,
        report: printed(view),
      });
      runs.push(answer.ms);
      made = answer.answer;
    }
    const bytes = Buffer.from(made.content, "base64");
    timings.files[`${name} as ${format}`] = {
      runs,
      bytes: bytes.length,
      ...(format === "pdf" ? { pages: pageCount(bytes) } : {}),
    };
  }
}

console.log(JSON.stringify(timings, null, 2));
