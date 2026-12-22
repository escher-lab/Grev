// Times the business's answers from the engine itself, over the development server. First the
// reports: sales tax by jurisdiction, tax by code, sales by customer and purchases by supplier
// over a year; the statement over a year of the customer with the most documents in it; ageing
// of every contact; job profit; the invoice journal; and who is due a reminder. Then the Sales,
// Purchases and Payments lists a page at a time, a contact's page, and a draft's figures each
// time it is saved. Last, it issues an invoice, enters a bill and records a payment, asking
// after each for every contact's open items and their ageing, and where lines wait in the
// inbox, for its first answer.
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
// Every change it makes is undone again, so the book is left as it was but for its history:
// run it on a copy.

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

const query = (body) => call("/query", body);
const dispatch = (body) => call("/dispatch", body);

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

// The customer and the supplier with the most documents that year.
async function busiestOf(name) {
  const answer = (await query(report(name, { from, to }))).answer;
  const rows = answer.body.groups.flatMap((group) => group.rows).filter((row) => row.contact);
  rows.sort((a, b) => b.documents - a.documents);
  if (!rows[0]) {
    throw new Error(`${name} names no contact in ${year}`);
  }
  return rows[0];
}
const busiest = await busiestOf("sales-by-customer");
const customer = busiest.contact.id;

const statement = report("contact-statement", { from, to, contact: customer });
const first = await query(statement);
timings.statement = {
  contact: busiest.contact.name,
  documents: busiest.documents,
  lines: first.answer.body.accounts.reduce((all, part) => all + part.lines.length, 0),
  runs: await thrice(statement),
};

timings.reminders = await thrice({ type: "reminders", on: to });

// The lists, as the Sales, Purchases and Payments tabs ask for them: the figures, how many there
// are, and the first page of 200, the first time each is asked for and twice more. Then a page
// from the middle, as a scroll there asks for it, and the first page of what the busiest
// customer's name finds, wherever those are in the list.
const pageOf = (body, offset) => ({ ...body, offset, limit: 200 });
timings.lists = {};
for (const [name, body] of [
  ["sales", { type: "invoices", side: "sales", search: "" }],
  ["purchases", { type: "invoices", side: "purchases", search: "" }],
  ["payments", { type: "payments", search: "" }],
]) {
  const firstPage = [];
  let count = 0;
  for (let run = 0; run < 3; run++) {
    const asked = await query(pageOf(body, 0));
    firstPage.push(asked.ms);
    count = asked.answer.matchCount;
  }
  timings.lists[name] = {
    count,
    firstPage,
    middlePage: await thrice(pageOf(body, Math.floor(count / 400) * 200)),
    found: await thrice(pageOf({ ...body, search: busiest.contact.name }, 0)),
  };
}
// The Sales tab's first page after a change, when its list is worked out anew.
await dispatch({ type: "setYearStart", yearStart: "01-02" });
timings.lists.salesAfterAChange = await thrice(
  pageOf({ type: "invoices", side: "sales", search: "" }, 0),
);
await undo(1);

timings.contactPage = await thrice({ type: "contactPage", id: customer });

/** A line of a document again, as a draft gives it. */
const lineOf = (line) => ({
  id: line.id,
  description: line.description,
  quantity: line.quantity,
  price: line.price,
  unit: line.unit,
  discount: line.discount,
  account: line.account?.id ?? "",
  taxCode: line.taxCode?.id ?? "",
  card: line.card,
  job: "",
  chargeTo: "",
});

/** A draft of ten lines, in the lines of the contact's latest document of a kind. */
async function draftLike(side, kind, contact) {
  const theirs = (await query({ type: "invoices", side, kind, contact, search: "" })).answer;
  const latest = theirs.invoices
    .filter((one) => one.state === "issued")
    .sort((a, b) => b.date.localeCompare(a.date))[0];
  if (!latest) {
    throw new Error(`no ${kind} of ${contact} to copy`);
  }
  const model = (await query({ type: "invoice", id: latest.id })).answer;
  return {
    type: "saveInvoice",
    kind,
    contact,
    date: to,
    theirNumber: kind === "bill" ? "PERF-1" : "",
    orderRef: "",
    buyerRef: "",
    notes: "",
    memo: "",
    job: "",
    costs: [],
    lines: Array.from({ length: 10 }, (_, at) => ({
      ...lineOf(model.lines[at % model.lines.length]),
      id: undefined,
      quantity: String(at + 1),
    })),
  };
}

/** Every contact's open items and their ageing, asked for first after a change, then again. */
const afterAChange = async (side) => ({
  openItems: await thrice({ type: "openItems", settled: false }),
  ageing: await thrice({ type: "ageing", side, basis: "due", sort: "name", on: to }),
});

/** Takes back the latest changes, as many as there were. */
async function undo(changes) {
  for (let left = changes; left > 0; left--) {
    await dispatch({ type: "undo" });
  }
}

// A draft saved, and its page with the figures asked for, as each line typed saves it; then
// issued. Each time, one more of a line's quantity is typed.
const invoice = await draftLike("sales", "invoice", customer);
const made = await dispatch(invoice);
const id = made.answer.result.id;
timings.draft = { lines: invoice.lines.length, save: [made.ms], figures: [] };
for (let typed = 0; typed < 3; typed++) {
  const page = await query({ type: "invoice", id });
  timings.draft.figures.push(page.ms);
  const lines = page.answer.lines.map(lineOf);
  lines[typed].quantity = String(Number(lines[typed].quantity) + 1);
  timings.draft.save.push((await dispatch({ ...invoice, id, lines })).ms);
}
timings.draft.figures.push((await query({ type: "invoice", id })).ms);
timings.issue = (await dispatch({ type: "issueInvoice", id })).ms;
timings.afterIssue = await afterAChange("sales");
await undo(5);

// A bill entered, from a draft in the lines of the busiest supplier's latest bill.
const supplier = (await busiestOf("purchases-by-supplier")).contact.id;
const bill = await draftLike("purchases", "bill", supplier);
const billId = (await dispatch(bill)).answer.result.id;
timings.bill = (await dispatch({ type: "postBill", id: billId })).ms;
timings.afterBill = await afterAChange("purchases");
await undo(2);

// A payment of the customer's oldest open invoice, or else of any open invoice, as the
// drawer proposes it.
const open = (await query({ type: "openItems", side: "sales", settled: false })).answer.items
  .filter((item) => item.kind === "invoice" && Number(item.open) > 0)
  .sort(
    (a, b) =>
      Number(b.contact === customer) - Number(a.contact === customer) ||
      a.date.localeCompare(b.date),
  );
const owed = open[0];
const payer = owed.contact;
const proposal = (
  await query({
    type: "paymentDraft",
    contact: payer,
    kind: "received",
    date: to,
    amount: owed.open,
    items: [owed.transaction],
  })
).answer;
const paid = await dispatch({
  type: "recordPayment",
  contact: payer,
  kind: "received",
  date: to,
  account: (proposal.account ?? proposal.accounts[0]).id,
  amount: proposal.amount,
  shares: proposal.items
    .filter((item) => Number(item.share) !== 0)
    .map((item) => ({ item: item.item.transaction, amount: item.share, discount: "" })),
  writeOff: "",
  number: "",
  description: "",
});
timings.payment = paid.ms;
timings.afterPayment = await afterAChange("sales");
await undo(1);

// The inbox's first answer after that change, and then again. It proposes payments of what is
// open, known by now, as it is in the app once the Overview has been shown.
const inbox = { type: "inbox", show: "all", filter: "", offset: 0, limit: 200 };
const waiting = (await query(inbox)).answer.totalCount;
if (waiting > 0) {
  await dispatch({ type: "setYearStart", yearStart: "01-02" });
  await undo(1);
  timings.inbox = { waiting, runs: await thrice(inbox) };
}

console.log(JSON.stringify(timings, null, 2));
