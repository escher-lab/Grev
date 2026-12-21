// Times the business reports' answers from the engine itself, over the development server:
// sales tax by jurisdiction, tax by code, sales by customer and purchases by supplier over a
// year; the statement over a year of the customer with the most documents in it; ageing of
// every contact; job profit; the invoice journal; and who is due a reminder.
//
//   1. python tools/perf/make_gnucash_book.py . <folder> --invoices 20000 --others 80000
//   2. books import <folder>/business.gnucash <dir>   an optimized build of the command line
//   3. books serve <dir> --port 4329
//   4. node tools/perf/measure-business.mjs [port] [year]
//
// The year is the last one the generated book covers, 2024, unless given. It prints JSON, in
// milliseconds, each a whole round trip on this computer: the first time each is asked for,
// and twice more. The first answer about open items builds the engine's cache of them, so the
// ageing asked for first carries that cost; the rest are timed as they are once it is built.

const base = `http://127.0.0.1:${process.argv[2] ?? "4329"}/api`;
const year = process.argv[3] ?? "2024";
const from = `${year}-01-01`;
const to = `${year}-12-31`;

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
  type: "businessReport",
  report: name,
  basis: "due",
  sort: "name",
  today: to,
  ...options,
});

const timings = { year };

// Ageing first: the first answer about open items builds the cache of them.
timings.receivablesAgeing = await thrice(report("receivables-ageing", { to }));
timings.payablesAgeing = await thrice(report("payables-ageing", { to }));

timings.overAYear = {};
for (const name of [
  "sales-tax-by-jurisdiction",
  "tax-by-code",
  "sales-by-customer",
  "purchases-by-supplier",
  "job-profit",
  "invoice-journal",
]) {
  timings.overAYear[name] = await thrice(report(name, { from, to }));
}

// The statement of the customer with the most documents that year.
const sales = (await call("/query", report("sales-by-customer", { from, to }))).answer;
const rows = sales.body.groups.flatMap((group) => group.rows).filter((row) => row.contact);
rows.sort((a, b) => b.documents - a.documents);
const busiest = rows[0];
if (busiest) {
  const statement = report("contact-statement", { from, to, contact: busiest.contact.id });
  const first = await call("/query", statement);
  const lines = first.answer.body.accounts.reduce((all, part) => all + part.lines.length, 0);
  timings.statement = {
    contact: busiest.contact.name,
    documents: busiest.documents,
    lines,
    runs: await thrice(statement),
  };
}

timings.reminders = await thrice({ type: "reminders", on: to });

console.log(JSON.stringify(timings, null, 2));
