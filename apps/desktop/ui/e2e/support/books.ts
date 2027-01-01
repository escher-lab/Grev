// The made-up books that the checks open, and the files that a person would choose for them.
// Every name, number and figure in them is invented.

import { execFile } from "node:child_process";
import { copyFileSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { promisify } from "node:util";
import type { Command, CommandResult } from "../../src/engine/bindings";
import { type Engine, start } from "./engine";
import { books, environment, files, made, program, project } from "./places";

/**
 * - `Studio`: a household and a small business in the United States, with investments. Most checks
 *   open this one.
 * - `Atelier`: a German business that keeps its book in euros, with customers who pay in others.
 * - `Overseas`: one in the United States that charges German VAT.
 * - `Unnamed`: one that says neither where it is nor its VAT number, with a tax code of its own.
 * - `Empty`: a new book, as somebody first sees it.
 * - `Damaged`: one that does not open, with a copy to go back to.
 */
export type BookName = "Studio" | "Atelier" | "Overseas" | "Unnamed" | "Empty" | "Damaged";

/** What the checks have to find again, each under a name: ids, and what a customer is called. */
export type Made = Record<string, string>;

const list = join(made, "made.json");

/** What was made for the checks, as `makeBooks` left it. */
export function whatWasMade(): Made {
  return JSON.parse(readFileSync(list, "utf8")) as Made;
}

const making = join(made, "making");
const run = promisify(execFile);

async function grev(...words: string[]): Promise<string> {
  const options = { env: environment(making), encoding: "utf8", windowsHide: true } as const;
  return (await run(program(), words, options)).stdout;
}

/** The files that a person would choose, by what they are. */
export const papers = {
  statement: join(files, "checking.csv"),
  otherStatement: join(files, "business.ofx"),
  /** The `month` at the bank, for a new book. */
  month: join(files, "month.ofx"),
  prices: join(files, "prices.csv"),
  taxRates: join(files, "rates.csv"),
  gnucash: join(files, "small-firm.gnucash"),
  receipts: join(files, "receipts"),
  offer: join(files, "offer.json"),
  offerRefused: join(files, "offer-refused.json"),
  /** A receipt that is not in the book yet. */
  unread: join(files, "another-receipt.png"),
  /** A folder that holds the copies of a book. Nothing else is put there. */
  secondPlace: join(files, "second-place"),
  /** An empty folder, to keep copies in as well. */
  anotherPlace: join(files, "another-place"),
  /** An empty folder, to take everything out into. */
  takenOut: join(files, "taken-out"),
};

/** The day `days` from today, as the engine writes one. */
export function day(days: number): string {
  const then = new Date();
  then.setDate(then.getDate() + days);
  return [then.getFullYear(), then.getMonth() + 1, then.getDate()]
    .map((part) => String(part).padStart(2, "0"))
    .join("-");
}

/** What the bank has of a month, and some of the name of the account in a new book that each is for. */
export const month = [
  { payee: "Harbour Tools payroll", amount: 2400, date: day(-27), account: "salary" },
  { payee: "Corner Grocer", amount: -54.2, date: day(-21), account: "groceries" },
  { payee: "City Trams", amount: -18, date: day(-14), account: "transport" },
  { payee: "Light and Water", amount: -73.45, date: day(-6), account: "utilities" },
];

/** A statement of the `month` as banks write one, for a book that began with nothing. */
function statementOfMonth(): string {
  const on = (date: string) => date.replaceAll("-", "");
  const fine = "<STATUS>\n<CODE>0\n<SEVERITY>INFO\n</STATUS>";
  const lines = month.map(
    ({ payee, amount, date }, at) => `<STMTTRN>
<TRNTYPE>${amount < 0 ? "POS" : "DEP"}
<DTPOSTED>${on(date)}
<TRNAMT>${amount.toFixed(2)}
<FITID>${on(date)}${at}
<NAME>${payee}
</STMTTRN>`,
  );
  const closing = month.reduce((sum, { amount }) => sum + amount, 0);
  return `OFXHEADER:100
DATA:OFXSGML
VERSION:102
SECURITY:NONE
ENCODING:USASCII
CHARSET:1252
COMPRESSION:NONE
OLDFILEUID:NONE
NEWFILEUID:NONE

<OFX>
<SIGNONMSGSRSV1>
<SONRS>
${fine}
<DTSERVER>${on(day(0))}
<LANGUAGE>ENG
<FI>
<ORG>Fjordline Bank (made up)
<FID>99999
</FI>
</SONRS>
</SIGNONMSGSRSV1>
<BANKMSGSRSV1>
<STMTTRNRS>
<TRNUID>1
${fine}
<STMTRS>
<CURDEF>USD
<BANKACCTFROM>
<BANKID>999999999
<ACCTID>000123456789
<ACCTTYPE>CHECKING
</BANKACCTFROM>
<BANKTRANLIST>
<DTSTART>${on(day(-30))}
<DTEND>${on(day(-1))}
${lines.join("\n")}
</BANKTRANLIST>
<LEDGERBAL>
<BALAMT>${closing.toFixed(2)}
<DTASOF>${on(day(-1))}
</LEDGERBAL>
</STMTRS>
</STMTTRNRS>
</BANKMSGSRSV1>
</OFX>
`;
}

type Loose = { type: Command["type"] } & Record<string, unknown>;

/** An engine that takes commands with the parts left out that it can do without. */
interface Desk {
  engine: Engine;
  send(
    command: Loose,
  ): Promise<{ type: CommandResult["type"]; id: string } & Record<string, unknown>>;
}

/** Has the book `name` open while `work` adds to it. */
async function opened<T>(name: BookName, work: (desk: Desk) => Promise<T>): Promise<T> {
  const engine = await start(join(making, name), join(books, name));
  try {
    const send: Desk["send"] = async (command) =>
      (await engine.send(command as Command)).result as never;
    return await work({ engine, send });
  } finally {
    await engine.stop();
  }
}

const nobody = { lines: "", postcode: "", city: "", region: "", country: "" };
const at = (lines: string, postcode: string, city: string, country: string) => ({
  lines,
  postcode,
  city,
  region: "",
  country,
});

const contact = (name: string, more: Record<string, unknown>): Loose => ({
  type: "createContact",
  name,
  customer: true,
  supplier: false,
  employee: false,
  customerNumber: "",
  supplierNumber: "",
  employeeNumber: "",
  contact: "",
  email: "",
  phone: "",
  address: nobody,
  delivery: nobody,
  vatId: "",
  taxNumber: "",
  registration: "",
  endpointScheme: "",
  endpointId: "",
  buyerReference: "",
  iban: "",
  bic: "",
  currency: "",
  terms: "",
  taxCode: "",
  exemptReason: "",
  exemptCertificate: "",
  exemptUntil: "",
  incomeAccount: "",
  expenseAccount: "",
  cardAccount: "",
  pricesIncludeTax: false,
  discount: "",
  creditLimit: "",
  language: "en",
  documentFormat: "pdf",
  notes: "",
  active: true,
  ...more,
});

const line = (description: string, quantity: string, price: string, more = {}) => ({
  description,
  quantity,
  price,
  ...more,
});

/** Writes a document, and issues or enters it if it is to be more than a draft. */
async function write(
  desk: Desk,
  kind: string,
  who: string,
  date: string,
  lines: unknown[],
  more: Record<string, unknown> = {},
  finish = true,
): Promise<string> {
  const { id } = await desk.send({ type: "saveInvoice", kind, contact: who, date, lines, ...more });
  if (finish) {
    const type = { bill: "postBill", quote: "issueQuote" }[kind] ?? "issueInvoice";
    await desk.send({ type: type as Command["type"], id });
  }
  return id;
}

const monthly = {
  every: "monthly",
  interval: 1,
  monthDay: 1,
  weekend: "keep",
  times: null,
  endsOn: null,
};

async function studio(ids: Made): Promise<void> {
  const book = join(books, "Studio");
  const checking = "Assets:Current:Checking";
  const spread = ["--spread", "--business", "--investments"];
  await grev("sample", book, ...spread, "--transactions", "2500", "--years", "2", "--seed", "1");
  const receipts = ["--account", checking, "--count", "5", "--seed", "3", "--pictures"];
  await grev("sample-documents", papers.receipts, "--book", book, ...receipts);
  await grev(
    ...["sample-statement", book, papers.statement, "--format", "csv"],
    ...["--account", checking, "--lines", "12", "--seed", "5"],
  );
  await grev(
    ...["sample-statement", book, papers.otherStatement, "--format", "ofx"],
    ...["--account", "Liabilities:Credit cards:Visa", "--lines", "9", "--seed", "6"],
  );
  const einvoices = join(project, "crates/grev-docs/tests/fixtures/einvoice");
  const papersToKeep = [
    ...readdirSync(papers.receipts)
      .filter((file) => !file.endsWith(".json"))
      .map((file) => join(papers.receipts, file)),
    join(einvoices, "ubl-invoice.xml"),
    join(einvoices, "cii-en16931-invoice.xml"),
  ];
  await grev("add-document", book, "--wait", ...papersToKeep);
  const another = join(making, "another");
  await grev(
    ...["sample-documents", another, "--book", book, "--account", checking],
    ...["--count", "1", "--seed", "8", "--pictures"],
  );
  const picture = readdirSync(another).find(
    (file) => file.endsWith(".png") || file.endsWith(".jpg"),
  );
  copyFileSync(join(another, picture ?? ""), papers.unread);

  await opened("Studio", async (desk) => {
    const { engine, send } = desk;
    const { accounts } = await engine.ask({ type: "accounts" });
    for (const account of accounts) {
      ids[account.path] = account.id;
    }

    // Schedules: one with dates due, one that enters itself, and one that has ended.
    const rent = (amount: string) => [
      { account: "Expenses:Housing:Home insurance", amount },
      { account: checking, amount: `-${amount}` },
    ];
    await send({
      type: "createSchedule",
      description: "Home insurance",
      notes: "Policy H-2041",
      splits: rent("84.50"),
      startsOn: `${day(-32).slice(0, 7)}-01`,
      repeat: monthly,
      entry: "ask",
      daysAhead: 3,
      enabled: true,
    });
    await send({
      type: "createSchedule",
      description: "Streaming",
      splits: [
        { account: "Expenses:Leisure:Streaming", amount: "15.99" },
        { account: "Liabilities:Credit cards:Visa", amount: "-15.99" },
      ],
      startsOn: day(6),
      repeat: { ...monthly, monthDay: Number(day(6).slice(8)) },
      entry: "automatic",
      daysAhead: 0,
      enabled: true,
    });

    // Rules, and a layout that a CSV file is read with.
    await send({
      type: "createRule",
      name: "Coffee",
      condition: "coffee money:out",
      account: "Expenses:Food:Coffee",
      enabled: true,
    });
    await send({
      type: "createRule",
      name: "",
      condition: "telecom amount>40 amount<200 money:out",
      fromAccount: checking,
      account: "Expenses:Housing:Utilities:Phone",
      description: "Telephone and internet",
      enabled: true,
    });
    const content = readFileSync(papers.statement).toString("base64");
    const preview = await engine.ask({
      type: "previewStatement",
      file: { fileName: basename(papers.statement), content },
      reading: { part: 0 },
      account: checking,
    });
    if (!preview.csv) {
      throw new Error("The sample statement is not read as CSV.");
    }
    const { signature, layout } = preview.csv;
    await send({ type: "saveCsvLayout", name: "Checking, from the bank", signature, layout });
    await send({
      type: "importStatement",
      file: { fileName: basename(papers.statement), content },
      reading: { part: 0 },
      account: checking,
    });

    // A reconciliation that is finished, of the first half of what an account has.
    const savings = "Assets:Current:Savings";
    const { opening, entries } = await engine.ask({ type: "reconcile", account: savings });
    const settled = entries.slice(0, Math.ceil(entries.length / 2));
    const cents = (amount: string) => Math.round(Number(amount) * 100);
    const closing = settled.reduce((sum, one) => sum + cents(one.amount), cents(opening));
    await send({
      type: "finishReconciliation",
      account: savings,
      statementDate: settled.at(-1)?.date,
      closing: (closing / 100).toFixed(2),
      splits: settled.map((one) => one.splitId),
    });

    // This year's budget, which was made from what the year before it held.
    const year = day(0).slice(0, 4);
    const { budgets } = await engine.ask({ type: "budgets" });
    ids.budget = budgets.find((one) => one.startsOn.startsWith(year))?.id ?? "";

    // Reports saved by name.
    const statement = {
      kind: "statement",
      report: "income-statement",
      preset: "last_12_months",
    };
    ids.savedReport = (
      await send({
        type: "saveReport",
        name: "The last twelve months",
        notes: "",
        definition: statement,
      })
    ).id;

    // Documents of the business in each state that has a page of its own.
    const { contacts } = (await engine.ask({ type: "contacts" } as never)) as {
      contacts: {
        id: string;
        name: string;
        customer: boolean;
        supplier: boolean;
        employee: boolean;
      }[];
    };
    const customer =
      contacts.find((one) => one.name === "Harborview Books") ??
      contacts.find((one) => one.customer);
    const supplier =
      contacts.find((one) => one.name === "Inkwell Print Supply") ??
      contacts.find((one) => one.supplier);
    const employee = contacts.find((one) => one.employee);
    if (!customer || !supplier || !employee) {
      throw new Error("The sample book has no customer, supplier or employee.");
    }
    ids.customer = customer.id;
    ids.customerName = customer.name;
    ids.supplier = supplier.id;
    const { jobs } = await engine.ask({ type: "jobs", closed: false, search: "" });
    ids.job = (jobs.find((one) => one.costsWaiting > 0) ?? jobs[0])?.id ?? "";
    const poster = [
      line("Poster, printed on both sides", "40", "6.25"),
      line("Design, by the hour", "3.5", "85", { unit: "hour", discount: "10" }),
    ];
    ids.draft = await write(
      desk,
      "invoice",
      customer.id,
      day(-2),
      poster,
      { orderRef: "PO-118" },
      false,
    );
    ids.issued = await write(desk, "invoice", customer.id, day(-12), poster);
    ids.quote = await write(desk, "quote", customer.id, day(-5), poster);
    ids.credit = await write(
      desk,
      "credit_note",
      customer.id,
      day(-1),
      [line("Poster, damaged", "4", "6.25")],
      { credits: ids.issued },
      false,
    );
    ids.bill = await write(
      desk,
      "bill",
      supplier.id,
      day(-6),
      [line("Paper, 300 g", "12", "18.40")],
      { theirNumber: "R-5512" },
    );
    ids.billDraft = await write(
      desk,
      "bill",
      supplier.id,
      day(-3),
      [line("Ink", "2", "64")],
      { theirNumber: "R-5530" },
      false,
    );
    ids.voucher = await write(
      desk,
      "voucher",
      employee.id,
      day(-4),
      [line("Train to the print works", "1", "23.80")],
      {},
      false,
    );
    ids.paid = await write(desk, "invoice", customer.id, day(-30), poster);
    const { items } = await engine.ask({ type: "openItems", contact: customer.id, settled: false });
    const owed = items.find((one) => one.invoice === ids.paid);
    if (!owed) {
      throw new Error("The invoice to be paid is not among what is owed.");
    }
    const received = { contact: customer.id, kind: "received", account: checking };
    await send({
      type: "recordPayment",
      ...received,
      date: day(-11),
      amount: "100.00",
      shares: [{ item: owed.transaction, amount: "100.00", discount: "" }],
      writeOff: "",
      number: "2207",
      description: "",
    });
    // More than is owed: it stays on account, as a credit.
    await send({
      type: "recordPayment",
      ...received,
      date: day(-10),
      amount: "60.00",
      shares: [],
      writeOff: "",
      number: "2208",
      description: "",
    });
    await write(
      desk,
      "bill",
      supplier.id,
      day(-7),
      [line("Courier, for the posters", "1", "32.10", { chargeTo: customer.id })],
      { theirNumber: "R-5519" },
    );
    ids.template = (
      await send({
        type: "repeatInvoice",
        id: await write(desk, "invoice", customer.id, day(-8), [
          line("Care of the website", "1", "120"),
        ]),
        startsOn: day(20),
        repeat: { ...monthly, monthDay: Number(day(20).slice(8)) },
        issue: false,
        entry: "ask",
        daysAhead: 0,
        enabled: true,
      })
    ).template as string;

    // Nothing names any of these, so each can be deleted.
    await send({
      type: "createAccount",
      name: "Museums",
      parent: "Expenses:Leisure",
      placeholder: false,
    });
    await send({
      type: "createSecurity",
      code: "TRLW",
      name: "Tarnlow Water",
      exchange: "NYSE",
      places: 0,
      identifier: "",
      quoteSymbol: "",
      fetch: false,
    });
    await send(contact("Fernhill Ceramics", { customer: false, supplier: true }));
    await send({
      type: "saveJob",
      contact: customer.id,
      number: "",
      name: "Spring catalogue",
      reference: "",
      rate: "85",
      notes: "",
      open: true,
    });
    await send({
      type: "saveTerms",
      terms: {
        name: "Half a year",
        kind: "days",
        due: 180,
        cutoff: 0,
        discountDays: 0,
        discount: "",
        active: true,
      },
    });
    const values = [{ from: "2020-01-01", rate: "1.25", source: "" }];
    await send({
      type: "saveTaxRate",
      rate: {
        code: "CITY",
        name: "City tax",
        salesAccount: "",
        purchasesAccount: "",
        active: true,
        values,
      },
    });
    await send({
      type: "saveTaxCode",
      code: {
        code: "FAIR",
        name: "Sold at a fair, untaxed",
        sales: true,
        purchases: false,
        recoverable: false,
        selfAssessed: false,
        category: "",
        exemptionCode: "",
        exemptionReason: "",
        discountLowers: false,
        notes: {},
        active: true,
        rates: [],
      },
    });

    // One receipt is past the time that receipts are kept, and the file of another is still in the
    // book's folder though the book has let go of it.
    const { rows } = await engine.ask({ type: "documents", filter: "", offset: 0, limit: 50 });
    const [old, gone] = rows.filter((one) => /[.](jpg|png)$/.test(one.fileName));
    if (!old || !gone) {
      throw new Error("The sample receipts have no pictures.");
    }
    await send({
      type: "editDocument",
      id: old.id,
      kind: "receipt",
      title: "Receipt for a lamp",
      issuedOn: day(-1500),
      dueOn: null,
      supplier: "Outfitters",
      number: null,
      currency: null,
      total: "48.20",
      tax: null,
      notes: "",
    });
    await send({ type: "fileDocuments", ids: [old.id] });
    await send({ type: "setRetention", kind: "receipt", years: 3, countedFrom: "date" });
    await send({ type: "deleteDocuments", ids: [gone.id] });

    await engine.tell("backups/make", {});
  });
}

const INCOME = "Income:Other income";
const COSTS = "Expenses:Other expenses";
const LAKE = "Lakeside Press Inc. (made up)";
const FIRM = "Nordlicht Handel AG (erfunden)";
const WORKS = "Werkhaus Muster GmbH (erfunden)";
const SUPPLIER = "Rahmenbau Muster (erfunden)";
const taxed = (description: string, quantity: string, price: string, taxCode = "DE19", more = {}) =>
  line(description, quantity, price, { taxCode, account: INCOME, ...more });

async function atelier(ids: Made): Promise<void> {
  const book = join(books, "Atelier");
  const name = "Lindenhof Gestaltung GmbH (erfunden)";
  const owed = { receivable: "Assets:Forderungen", payable: "Liabilities:Verbindlichkeiten" };
  await grev("new", book, "--name", "Atelier (made up)", "--currency", "EUR");
  await grev(
    ...["business", book, "--name", name, "--country", "DE", "--language", "de"],
    ...["--receivable", owed.receivable, "--payable", owed.payable],
  );
  const accounts = [
    "--sales-account",
    "Liabilities:Umsatzsteuer",
    "--purchases-account",
    "Assets:Vorsteuer",
  ];
  await grev("tax-pack", book, "de", ...accounts);
  await grev("price", book, "EUR", day(-40), "1.0812", "--currency", "USD");
  await grev("price", book, "EUR", day(-9), "1.0905", "--currency", "USD");
  await opened("Atelier", async (desk) => {
    const { engine, send } = desk;
    await send({
      type: "setBusinessDetails",
      name,
      contact: "Mara Beispiel",
      address: at("Lindenallee 7", "12345", "Musterstadt", "DE"),
      email: "rechnung@example.com",
      phone: "+49 30 0000000",
      vatId: "DE000000000",
      taxNumber: "12/345/67890",
      iban: "DE36 0000 0000 0000 0000 00",
      language: "de",
      ...owed,
    });
    await send(
      contact(LAKE, { address: at("12 Mill Road", "05401", "Burlington", "US"), currency: "USD" }),
    );
    await send(
      contact(FIRM, {
        address: at("Hafenstrasse 9", "20095", "Hamburg", "DE"),
        vatId: "DE000000001",
        language: "de",
        buyerReference: "KST-4711",
        endpointScheme: "EM",
        endpointId: "einkauf@example.com",
        documentFormat: "factur_x",
      }),
    );
    await send(
      contact(WORKS, {
        address: at("Hallenweg 11", "28195", "Bremen", "DE"),
        language: "de",
        taxCode: "DE19",
        incomeAccount: INCOME,
      }),
    );
    await send(
      contact(SUPPLIER, {
        customer: false,
        supplier: true,
        address: at("Werkstrasse 5", "10999", "Berlin", "DE"),
      }),
    );

    const stand = [
      taxed("Stand design, handed over in Berlin", "1", "1000"),
      taxed("Handbook", "3", "24.50", "DE7"),
    ];
    ids.dollars = await write(desk, "invoice", LAKE, day(-20), stand);
    ids.partTaxed = await write(desk, "invoice", WORKS, day(-15), [
      taxed("Beratung", "3", "120"),
      taxed("Porto", "1", "8.50", ""),
    ]);
    ids.dollarDraft = await write(
      desk,
      "invoice",
      LAKE,
      day(-3),
      [taxed("Exhibition panels", "6", "145")],
      {},
      false,
    );
    // Before the first rate, so that it has to be typed.
    ids.noRateDraft = await write(
      desk,
      "invoice",
      LAKE,
      day(-60),
      [taxed("Sign for the shop", "1", "410")],
      {},
      false,
    );
    await write(
      desk,
      "bill",
      SUPPLIER,
      day(-14),
      [taxed("Rahmen, Eiche", "3", "119", "DE19", { account: COSTS, chargeTo: WORKS })],
      { theirNumber: "R-77" },
    );
    await write(
      desk,
      "bill",
      SUPPLIER,
      day(-13),
      [taxed("Glas, entspiegelt", "3", "40", "DE19", { account: COSTS, chargeTo: WORKS })],
      { theirNumber: "R-78" },
    );
    const { costs } = (await engine.ask({ type: "costsToCharge" } as never)) as {
      costs: { line: string }[];
    };
    ids.costDraft = await write(
      desk,
      "invoice",
      WORKS,
      day(-2),
      [taxed("Rahmung, Arbeit", "5", "65")],
      { costs: costs.slice(0, 1).map((one) => ({ line: one.line, markup: "" })) },
      false,
    );
  });
}

async function overseas(ids: Made): Promise<void> {
  const book = join(books, "Overseas");
  await grev("new", book, "--name", "Overseas (made up)", "--currency", "USD");
  await grev(
    ...["business", book, "--name", "Harbor Lane Studio (made up)", "--address", "5 Harbor Lane"],
    ...["--postcode", "04101", "--city", "Portland", "--country", "US", "--vat-id", "DE000000009"],
    ...["--receivable", "Assets:Accounts receivable", "--payable", "Liabilities:Accounts payable"],
  );
  const accounts = [
    "--sales-account",
    "Liabilities:VAT payable",
    "--purchases-account",
    "Assets:VAT receivable",
  ];
  await grev("tax-pack", book, "de", ...accounts);
  await opened("Overseas", async (desk) => {
    await desk.send(
      contact(FIRM, { address: at("Hafenstrasse 9", "20095", "Hamburg", "DE"), language: "de" }),
    );
    ids.keptInDollars = await write(
      desk,
      "invoice",
      FIRM,
      day(-9),
      [taxed("Messestand, Aufbau", "2", "60.50")],
      {},
      false,
    );
  });
}

async function unnamed(ids: Made): Promise<void> {
  const book = join(books, "Unnamed");
  await grev("new", book, "--name", "Unnamed (made up)", "--currency", "EUR");
  await grev(
    ...["business", book, "--name", "Atelier ohne Anschrift (erfunden)"],
    ...["--receivable", "Assets:Owed to us", "--payable", "Liabilities:Owed by us"],
  );
  const rate = ["--rate", "20", "--from", "2020-01-01", "--sales-account", "Liabilities:VAT"];
  await grev("tax-rate", book, "OWN-S", "--name", "Own rate", ...rate);
  await grev("tax-code", book, "OWN", "--name", "Own code", "--rates", "OWN-S", "--category", "S");
  await grev("price", book, "EUR", day(-20), "1.0841", "--currency", "USD");
  await opened("Unnamed", async (desk) => {
    await desk.send(
      contact(LAKE, { address: at("12 Mill Road", "05401", "Burlington", "US"), currency: "USD" }),
    );
    ids.noCountry = await write(
      desk,
      "invoice",
      LAKE,
      day(-3),
      [taxed("Exhibition panels", "6", "145", "OWN")],
      {},
      false,
    );
  });
}

/** A new book, and one with a copy in a second place that has been damaged since. */
async function plain(): Promise<void> {
  await grev("new", join(books, "Empty"), "--name", "Our household", "--currency", "USD");
  const book = join(books, "Damaged");
  await grev("new", book, "--name", "Garden club (made up)", "--currency", "USD");
  await grev("backup", book, "--to", papers.secondPlace);
  const file = join(book, "book.db");
  const content = readFileSync(file);
  writeFileSync(file, content.fill(0xa5, 4096));
}

/** Makes every book, and every file that a person would choose. */
export async function makeBooks(): Promise<void> {
  const empty = [papers.secondPlace, papers.anotherPlace, papers.takenOut];
  for (const folder of [books, files, making, ...empty]) {
    mkdirSync(folder, { recursive: true });
  }
  const offer = {
    version: "9.8.7",
    pub_date: `${day(-3)}T09:00:00Z`,
    notes:
      "- The register keeps its place when a statement comes in.\n" +
      "- Reports can be saved as workbooks with their charts.\n" +
      "- Invoices in other currencies show the tax in your own as well.",
  };
  writeFileSync(papers.offer, JSON.stringify(offer));
  writeFileSync(papers.offerRefused, JSON.stringify({ ...offer, fails: "refused" }));
  copyFileSync(join(project, "crates/grev-import/tests/fixtures/business.gnucash"), papers.gnucash);
  writeFileSync(
    papers.prices,
    `Date,Symbol,Close\n${day(-3)},AMIN,21.05\n${day(-2)},AMIN,21.40\n${day(-2)},COEN,101.92\n`,
  );
  writeFileSync(
    papers.taxRates,
    "Location Code,Name,Rate\n1700,Seattle,0.1035\n1701,Bellevue,0.1020\n1702,Tacoma,0.1030\n",
  );
  writeFileSync(papers.month, statementOfMonth());

  const ids: Made = {};
  await Promise.all([studio(ids), atelier(ids), overseas(ids), unnamed(ids), plain()]);
  writeFileSync(list, JSON.stringify(ids, null, 1));
}
