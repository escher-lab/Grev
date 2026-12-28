// A stand-in for the engine's business documents and payments: drafts, invoices and credit
// notes issued, bills and vouchers entered, payments recorded and set against what they settle,
// kept in memory with a few made up to begin with. Figures are worked out simply, in cents; the
// real engine's rules are tested in Rust.

import type {
  AccountRef,
  Answer,
  Command,
  CommodityView,
  ContactPageView,
  ContactSummary,
  CostView,
  CountryVat,
  DocumentFormat,
  DocumentSummary,
  ErrorReport,
  InvoiceFormat,
  InvoiceKind,
  InvoiceLineInput,
  InvoiceLink,
  InvoicePage,
  InvoicePageTax,
  InvoiceSentView,
  InvoiceSide,
  InvoiceState,
  InvoiceSummary,
  JobLink,
  JobPage,
  JobSummary,
  OpenItemKind,
  OpenItemView,
  Outcome,
  OverviewBusiness,
  OwnTemplate,
  PaymentDraftItem,
  PaymentDraftQuery,
  PaymentDraftView,
  PaymentKind,
  PaymentSummary,
  PaymentsQuery,
  PaymentsView,
  Query,
  RecordPayment,
  Reversible,
  ScheduleView,
  SettledView,
  VatLeftOut,
} from "../engine";

/** What a file of each format is called and served as, as the engine names them. */
const FILES: Record<InvoiceFormat, { extension: string; mediaType: string }> = {
  pdf: { extension: "pdf", mediaType: "application/pdf" },
  factur_x: { extension: "pdf", mediaType: "application/pdf" },
  xrechnung: { extension: "xml", mediaType: "application/xml" },
};

/** The day the stand-in counts from. */
const TODAY = "2027-01-15";
/** A week on: what falls due by then is due soon. */
const WEEK_ON = "2027-01-22";
/** That day's evening in New York, where the tests are: already the 16th in UTC, as times are kept. */
const TONIGHT = "2027-01-16T01:30:00Z";

interface Line extends InvoiceLineInput {
  id: string;
}

interface Document {
  id: string;
  kind: InvoiceKind;
  state: InvoiceState;
  contact: string;
  date: string;
  dueDate: string | null;
  number: string;
  theirNumber: string;
  orderRef: string;
  buyerRef: string;
  notes: string;
  memo: string;
  pricesIncludeTax: boolean;
  credits: string | null;
  lines: Line[];
  sends: InvoiceSentView[];
  /** The job it is for, by id. */
  job?: string | null;
  /** For an invoice made from a quote, the quote, by id. */
  quote?: string | null;
  /** An early-payment discount its terms give: so many percent off, if paid by a day. */
  discount?: { percent: number; until: string };
  /** The tax it charges, for one that came from GnuCash. */
  taxes?: InvoicePageTax[];
  /** The currency it is in, where that is not the book's. */
  currency?: CommodityView;
  /** The rate it was issued at, where one was typed. */
  rate?: string;
  /** For a repeating invoice's template: its schedule, and whether each one is issued at once. */
  repeats?: { schedule: ScheduleView | null; issues: boolean };
}

/** A job for a customer or supplier. */
interface Job {
  id: string;
  contact: string;
  number: string;
  name: string;
  reference: string;
  rate: string;
  notes: string;
  open: boolean;
}

/** A payment recorded: the money that moved, and what it settled beyond it. */
interface Payment {
  transaction: string;
  kind: PaymentKind;
  contact: string;
  date: string;
  /** The money account, by path. */
  account: string;
  /** What moved through it, in cents of the currency of what it settles. */
  amount: number;
  /** The same in cents of the account's own currency, where that is another. */
  moved?: number;
  /** The rate typed for it, where one was. */
  rate?: string;
  /** Discounts taken and a difference written off, in cents. */
  beyond: number;
  /** Of that, the difference written off. */
  writeOff?: number;
  number: string;
  description: string;
  /** The currency of what it settles, where that is not the book's. */
  currency?: CommodityView;
}

/** Two of one contact's items set against each other, by transaction, for so many cents. */
interface Allocation {
  id: string;
  first: string;
  second: string;
  amount: number;
  /** Of that, the early-payment discount taken. */
  discount: number;
}

/** An item in a receivable or payable account, as the stand-in works it out. */
interface Item {
  transaction: string;
  side: InvoiceSide;
  contact: string;
  kind: OpenItemKind;
  invoice: string | null;
  number: string;
  description: string;
  date: string;
  dueDate: string | null;
  /** Signed the way the account is owed, in cents: positive is owed, negative a credit. */
  amount: number;
  /** For a payment: its money account, by path. */
  money: string | null;
  /** The currency it is in, where that is not the book's. */
  currency?: CommodityView;
}

/** What the Overview says of the business. */
export interface BusinessAtAGlance {
  figures: OverviewBusiness;
  overdueInvoices: number;
  billsDue: number;
  salesDrafts: number;
  purchaseDrafts: number;
  unallocatedPayments: number;
}

export interface FakeInvoices {
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
  /** What the latest command did, for Undo to say, once. */
  takeAction: () => Reversible | null;
  /** Takes back the latest send, as undo does. */
  undoSend: () => void;
  /** What the Overview says of the business. */
  overview: () => BusinessAtAGlance;
}

function failure(code: string, details: Record<string, string> = {}): ErrorReport {
  return { code, message: code, details };
}

const SALES: InvoiceKind[] = ["invoice", "credit_note", "quote", "template"];

/** Whether a kind posts to the books when issued: a quote and a template never do. */
function posts(kind: InvoiceKind): boolean {
  return kind !== "quote" && kind !== "template";
}

/** The kind of open item a document that posts makes. */
function itemKind(kind: InvoiceKind): OpenItemKind {
  return kind === "quote" || kind === "template" ? "invoice" : kind;
}

function sideOf(kind: InvoiceKind): InvoiceSide {
  return SALES.includes(kind) ? "sales" : "purchases";
}

function prefixOf(kind: InvoiceKind): string {
  switch (kind) {
    case "invoice":
      return "INV";
    case "credit_note":
      return "CN";
    case "quote":
      return "Q";
    case "voucher":
      return "EXP";
    default:
      return "BILL";
  }
}

/** The side of the business a payment belongs to: a customer's, or a supplier's or employee's. */
function paymentSide(kind: PaymentKind): InvoiceSide {
  return kind === "received" || kind === "refund_to_them" ? "sales" : "purchases";
}

/** What is wrong with a payment of a kind that a contact, for want of a role, cannot have. */
function misfitOf(contact: ContactSummary, kind: PaymentKind): ErrorReport | null {
  const sales = paymentSide(kind) === "sales";
  return (sales ? contact.customer : contact.supplier || contact.employee)
    ? null
    : failure("payment.contact", { name: contact.name, role: sales ? "customer" : "supplier" });
}

/** Whether a payment settles what is owed, rather than paying back a credit. */
function settlesOwed(kind: PaymentKind): boolean {
  return kind === "received" || kind === "paid";
}

const text = (value: number) => (value / 100).toFixed(2);

/** Decimal text as cents, or null where it is not a figure of at most two places. */
function cents(decimal: string): number | null {
  const trimmed = decimal.trim();
  return /^-?\d+(\.\d{1,2})?$/.test(trimmed) ? Math.round(Number(trimmed) * 100) : null;
}

/** Whole days from one date to another. */
function daysBetween(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / 86_400_000);
}

function amountOf(line: InvoiceLineInput): number {
  const quantity = line.quantity === "" ? 1 : Number(line.quantity);
  const discount = line.discount === "" ? 0 : Number(line.discount);
  return Math.round(quantity * Number(line.price || "0") * (1 - discount / 100) * 100);
}

/** The accounts money moves through, as the fake engine's chart has them. */
const MONEY = ["Assets:Checking", "Assets:Cash", "Liabilities:Credit card"];
/** One more, in the other currency something is owed in. */
const MONEY_ABROAD = "Assets:Euro account";

/** What one of the book's currency is worth in any other, and the other way about, every day
 * from the first the price list has. */
const RATE_ABROAD = "0.8";
const RATE_HOME = "1.25";
const RATES_FROM = "2026-01-01";

/** Where differences are written off, for a business that has said. */
const WRITE_OFFS = "Expenses:Rounding";

export function fakeInvoices(
  usd: CommodityView,
  contacts: () => ContactSummary[],
  account: (role: "receivable" | "payable") => AccountRef | null,
  options: {
    seeded: boolean;
    /** Whether the bakery has a job, a cost waiting to be charged on and an issued quote. */
    jobs?: boolean;
    /** Whether the bakery has paid the November invoice, with 50.00 over left on account,
     * and Northmill has been paid part of its bill. */
    payments?: boolean;
    /** Whether GnuCash's documents are here: an invoice taxed a fixed amount, and a draft whose
     * line says which days it was for. */
    fromGnucash?: boolean;
    /** Another currency the bakery owes an invoice in, past due. */
    lateIn?: CommodityView;
    /** Another currency the bakery has two quotes in: one waiting for an answer, and one accepted
     * and not yet invoiced. */
    quotesIn?: CommodityView;
    /** Another currency the bakery has paid 120.00 in: 100.00 against the invoice it owes in that
     * currency, where it owes one, and the rest on account. */
    paymentsIn?: CommodityView;
    /** Another currency the bakery's job has an invoice in, and a cost waiting to be charged on,
     * beside one for no job. */
    jobsIn?: CommodityView;
    /** Another currency the bakery has two drafts in: one dated before the price list has a rate
     * for it, and one after. */
    draftsIn?: CommodityView;
    /** Another currency the bakery usually pays in, which nothing need have been owed in yet. */
    usuallyIn?: CommodityView;
    /** The VAT in what an invoice in another currency comes to, in percent, as though it were due
     * in the book's own; or why the engine gives no figure for it. */
    vat?: number | VatLeftOut;
    /** The schedule of a repeating invoice to the bakery, each one issued at once. */
    repeating?: ScheduleView;
    /** Whether two documents came to less than nothing: an invoice that gives the bakery 30.00
     * back, and a bill that gives back 20.00 of Northmill's. Both are past their day. */
    belowNothing?: boolean;
    /** Whether the business has said where differences are written off. */
    writesOff?: boolean;
    /** Whether the bakery has been paid back 20.00 of what it paid, of which 1.50 was a charge. */
    refundCharged?: boolean;
    /** What a contact takes their documents as; PDF where not said. */
    formatOf?: (contactId: string) => DocumentFormat;
    /** How many invoices the bakery was sent before these, each paid in full when it fell due,
     * so that the Sales and Payments lists run to pages. */
    older?: number;
  },
): FakeInvoices {
  let made = 0;
  const id = (prefix: string) => {
    made += 1;
    return `${prefix}-${made}`;
  };
  let action: Reversible | null = null;
  /** The book's own invoice template, where it keeps one. */
  let template: OwnTemplate | null = null;
  const line = (description: string, quantity: string, price: string): Line => ({
    id: id("line"),
    description,
    quantity,
    price,
    unit: "",
    discount: "",
    account: "",
    taxCode: "",
    card: false,
    job: "",
    chargeTo: "",
  });
  const seeds: Document[] = [
    {
      id: "doc-january",
      kind: "invoice",
      state: "issued",
      contact: "contact-bakery",
      date: "2027-01-05",
      dueDate: "2027-02-04",
      number: "INV-2027-0001",
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "Agreed by phone: ten hours at most.",
      pricesIncludeTax: false,
      credits: null,
      lines: [line("Design work", "10", "85")],
      sends: [],
      discount: { percent: 2, until: "2027-01-15" },
    },
    {
      id: "doc-november",
      kind: "invoice",
      state: "issued",
      contact: "contact-bakery",
      date: "2026-11-01",
      dueDate: "2026-12-01",
      number: "INV-2026-0007",
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      lines: [line("Old job", "1", "100")],
      sends: [],
    },
    {
      id: "doc-draft",
      kind: "invoice",
      state: "draft",
      contact: "contact-bakery",
      date: TODAY,
      dueDate: null,
      number: "",
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      lines: [line("Printing", "3", "19.99")],
      sends: [],
    },
    {
      id: "doc-paper",
      kind: "bill",
      state: "issued",
      contact: "contact-mill",
      date: "2027-01-10",
      dueDate: "2027-01-20",
      number: "BILL-2027-0001",
      theirNumber: "NP-4471",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      lines: [line("Paper", "10", "20")],
      sends: [],
    },
  ];
  let jobs: Job[] = [];
  if (options.seeded && options.jobs) {
    jobs = [
      {
        id: "job-fitout",
        contact: "contact-bakery",
        number: "J-0001",
        name: "Shop fit-out",
        reference: "BK-77",
        rate: "85",
        notes: "",
        open: true,
      },
    ];
    seeds.push(
      {
        id: "doc-shelving",
        kind: "bill",
        state: "issued",
        contact: "contact-mill",
        date: "2027-01-12",
        dueDate: "2027-02-11",
        number: "BILL-2027-0002",
        theirNumber: "NP-4502",
        orderRef: "",
        buyerRef: "",
        notes: "",
        memo: "",
        pricesIncludeTax: false,
        credits: null,
        lines: [
          {
            ...line("Shelving", "2", "60"),
            chargeTo: "contact-bakery",
            job: "job-fitout",
          },
        ],
        sends: [],
      },
      {
        id: "doc-quote",
        kind: "quote",
        state: "issued",
        contact: "contact-bakery",
        date: "2027-01-06",
        dueDate: "2027-02-05",
        number: "Q-2027-0001",
        theirNumber: "",
        orderRef: "",
        buyerRef: "",
        notes: "",
        memo: "",
        pricesIncludeTax: false,
        credits: null,
        lines: [line("Shop sign", "1", "500")],
        sends: [],
        job: "job-fitout",
      },
    );
  }
  if (options.seeded && options.jobs && options.jobsIn) {
    const common = {
      state: "issued" as const,
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      currency: options.jobsIn,
    };
    seeds.push(
      {
        ...common,
        id: "doc-sign-abroad",
        kind: "invoice",
        contact: "contact-bakery",
        date: "2027-01-09",
        dueDate: "2027-02-08",
        number: "INV-2027-0002",
        lines: [line("Sign for the shop abroad", "1", "90")],
        sends: [],
        job: "job-fitout",
      },
      {
        ...common,
        id: "doc-postage-abroad",
        kind: "bill",
        contact: "contact-mill",
        date: "2027-01-13",
        dueDate: "2027-02-12",
        number: "BILL-2027-0003",
        lines: [
          {
            ...line("Postage abroad", "1", "30"),
            chargeTo: "contact-bakery",
            job: "job-fitout",
          },
          { ...line("Samples", "1", "15"), chargeTo: "contact-bakery" },
        ],
        sends: [],
      },
    );
  }
  if (options.seeded && options.fromGnucash) {
    const fee = (amount: string): InvoicePageTax => ({
      code: "RECYCLING",
      codeName: "Recycling",
      rateCode: "RECYCLING-0.50",
      rateName: "Recycling fees",
      rate: "",
      base: "40.00",
      amount,
    });
    const common = {
      kind: "invoice" as const,
      contact: "contact-bakery",
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      sends: [],
    };
    seeds.push(
      {
        ...common,
        id: "doc-gnucash",
        state: "issued",
        date: "2026-12-20",
        dueDate: "2027-01-19",
        number: "000012",
        lines: [{ ...line("Boxes", "20", "2"), taxCode: "RECYCLING", periodFrom: "2026-12-18" }],
        taxes: [fee("0.50")],
      },
      {
        ...common,
        id: "doc-gnucash-draft",
        state: "draft",
        date: "2027-01-08",
        dueDate: null,
        number: "",
        lines: [
          {
            ...line("Deliveries", "20", "2"),
            taxCode: "RECYCLING",
            periodFrom: "2027-01-04",
            periodTo: "2027-01-08",
          },
        ],
        taxes: [fee("0.00")],
      },
    );
  }
  if (options.seeded && options.lateIn) {
    seeds.push({
      id: "doc-abroad",
      kind: "invoice",
      state: "issued",
      contact: "contact-bakery",
      date: "2026-11-20",
      dueDate: "2026-12-20",
      number: "INV-2026-0008",
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      lines: [line("Stand design", "1", "500")],
      sends: [],
      currency: options.lateIn,
    });
  }
  if (options.seeded && options.draftsIn) {
    for (const [name, date, words, price] of [
      ["doc-draft-early", "2025-12-30", "Shop sign", "100"],
      ["doc-draft-abroad", "2027-01-14", "Window sign", "40"],
    ] as const) {
      seeds.push({
        id: name,
        kind: "invoice",
        state: "draft",
        contact: "contact-bakery",
        date,
        dueDate: null,
        number: "",
        theirNumber: "",
        orderRef: "",
        buyerRef: "",
        notes: "",
        memo: "",
        pricesIncludeTax: false,
        credits: null,
        lines: [line(words, "1", price)],
        sends: [],
        currency: options.draftsIn,
      });
    }
  }
  if (options.seeded && options.repeating?.invoice) {
    seeds.push({
      id: options.repeating.invoice.template,
      kind: "template",
      state: "draft",
      contact: "contact-bakery",
      date: TODAY,
      dueDate: null,
      number: "",
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      lines: [line("Upkeep", "1", options.repeating.amount)],
      sends: [],
      currency: options.repeating.currency,
      repeats: { schedule: options.repeating, issues: options.repeating.invoice.issues },
    });
  }
  if (options.seeded && options.belowNothing) {
    const common = {
      state: "issued" as const,
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      sends: [],
    };
    seeds.push(
      {
        ...common,
        id: "doc-deposit",
        kind: "invoice",
        contact: "contact-bakery",
        date: "2026-12-10",
        dueDate: "2026-12-10",
        number: "INV-2026-0009",
        lines: [line("Deposit given back", "-1", "30")],
      },
      {
        ...common,
        id: "doc-returned",
        kind: "bill",
        contact: "contact-mill",
        date: "2026-12-12",
        dueDate: "2026-12-12",
        number: "BILL-2026-0009",
        lines: [line("Paper sent back", "-1", "20")],
      },
    );
  }
  if (options.seeded && options.quotesIn) {
    const common = {
      kind: "quote" as const,
      contact: "contact-bakery",
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      currency: options.quotesIn,
    };
    seeds.push(
      {
        ...common,
        id: "doc-quote-abroad",
        state: "issued",
        date: "2027-01-07",
        dueDate: "2027-02-06",
        number: "Q-2027-0002",
        lines: [line("Stand design", "1", "500")],
        sends: [],
      },
      {
        ...common,
        id: "doc-quote-abroad-accepted",
        state: "accepted",
        date: "2027-01-08",
        dueDate: "2027-02-07",
        number: "Q-2027-0003",
        lines: [line("Price list", "1", "200")],
        sends: [],
      },
    );
  }
  // The older invoices, one a day back from the end of October 2026, and their payments. Each
  // is paid in full, so the figures over the lists stay what they are without them.
  const olderPayments: Payment[] = [];
  const olderAllocations: Allocation[] = [];
  for (let at = 0; options.seeded && at < (options.older ?? 0); at += 1) {
    const day = (offset: number) =>
      new Date(Date.UTC(2026, 9, 31 - at + offset)).toISOString().slice(0, 10);
    const paid = `txn-pay-older-${at}`;
    seeds.push({
      id: `doc-older-${at}`,
      kind: "invoice",
      state: "issued",
      contact: "contact-bakery",
      date: day(0),
      dueDate: day(30),
      number: `INV-2025-${String(at + 1).padStart(4, "0")}`,
      theirNumber: "",
      orderRef: "",
      buyerRef: "",
      notes: "",
      memo: "",
      pricesIncludeTax: false,
      credits: null,
      lines: [line("Bread labels", "1", "100")],
      sends: [],
    });
    olderPayments.push({
      transaction: paid,
      kind: "received",
      contact: "contact-bakery",
      date: day(30),
      account: "Assets:Checking",
      amount: 10000,
      beyond: 0,
      number: String(5001 + at),
      description: "",
    });
    olderAllocations.push({
      id: `alloc-older-${at}`,
      first: paid,
      second: `txn-doc-older-${at}`,
      amount: 10000,
      discount: 0,
    });
  }
  const documents: Document[] = options.seeded ? seeds : [];
  const paying = options.seeded && options.payments === true;
  let payments: Payment[] = paying
    ? [
        {
          transaction: "txn-pay-bakery",
          kind: "received",
          contact: "contact-bakery",
          date: "2027-01-08",
          account: "Assets:Checking",
          amount: 15000,
          beyond: 0,
          number: "1042",
          description: "",
        },
        {
          transaction: "txn-pay-mill",
          kind: "paid",
          contact: "contact-mill",
          date: "2027-01-12",
          account: "Assets:Checking",
          amount: 8000,
          beyond: 0,
          number: "",
          description: "Part of the paper bill",
        },
      ]
    : [];
  let allocations: Allocation[] = paying
    ? [
        {
          id: "alloc-bakery",
          first: "txn-pay-bakery",
          second: "txn-doc-november",
          amount: 10000,
          discount: 0,
        },
        {
          id: "alloc-mill",
          first: "txn-pay-mill",
          second: "txn-doc-paper",
          amount: 8000,
          discount: 0,
        },
      ]
    : [];
  if (options.seeded && options.paymentsIn) {
    payments = [
      ...payments,
      {
        transaction: "txn-pay-abroad",
        kind: "received",
        contact: "contact-bakery",
        date: "2027-01-11",
        account: "Assets:Checking",
        amount: 12000,
        moved: 15000,
        beyond: 0,
        number: "",
        description: "",
        currency: options.paymentsIn,
      },
    ];
    if (options.lateIn) {
      allocations = [
        ...allocations,
        {
          id: "alloc-abroad",
          first: "txn-pay-abroad",
          second: "txn-doc-abroad",
          amount: 10000,
          discount: 0,
        },
      ];
    }
  }

  if (paying && options.refundCharged) {
    payments = [
      ...payments,
      {
        transaction: "txn-refund-bakery",
        kind: "refund_to_them",
        contact: "contact-bakery",
        date: "2027-01-13",
        account: "Assets:Checking",
        amount: 1850,
        beyond: 150,
        writeOff: 150,
        number: "",
        description: "",
      },
    ];
    allocations = [
      ...allocations,
      {
        id: "alloc-refund",
        first: "txn-refund-bakery",
        second: "txn-pay-bakery",
        amount: 2000,
        discount: 0,
      },
    ];
  }
  payments = [...payments, ...olderPayments];
  allocations = [...allocations, ...olderAllocations];

  const find = (reference: string) => {
    const found = documents.find((one) => one.id === reference || one.number === reference);
    if (!found) {
      throw failure("invoice.not_found", { reference });
    }
    return found;
  };
  const contactOf = (contactId: string): ContactSummary => {
    const found = contacts().find((one) => one.id === contactId);
    if (!found) {
      throw failure("contact.not_found", { reference: contactId });
    }
    return found;
  };
  const moneyRef = (path: string): AccountRef => ({
    id: path,
    path,
    kind: path.startsWith("Liabilities") ? "liability" : "asset",
    commodity: path === MONEY_ABROAD && options.lateIn ? options.lateIn : usd,
  });
  /** What is owed on a side is kept in an account for each currency. */
  const owedAccount = (side: InvoiceSide, currency: CommodityView = usd): AccountRef =>
    (currency.id === usd.id ? account(side === "sales" ? "receivable" : "payable") : null) ?? {
      id: `acc-${side}-${currency.id}`,
      path: `${side}:${currency.code}`,
      kind: side === "sales" ? "asset" : "liability",
      commodity: currency,
    };
  const netOf = (document: Document) => document.lines.reduce((sum, one) => sum + amountOf(one), 0);
  const taxOf = (document: Document) =>
    (document.taxes ?? []).reduce((sum, one) => sum + (cents(one.amount) ?? 0), 0);
  const totalOf = (document: Document) => netOf(document) + taxOf(document);
  // A credit is never due, as the engine says.
  const isCredit = (kind: InvoiceKind) => kind === "credit_note" || kind === "supplier_credit";

  // --- open items -------------------------------------------------------------------------

  /** Every allocation: those made, and each issued credit note against the document it credits. */
  const allAllocations = (): Allocation[] => [
    ...documents
      .filter((one) => one.credits !== null && one.state === "issued" && isCredit(one.kind))
      .map((one) => ({
        id: `alloc-${one.id}`,
        first: `txn-${one.id}`,
        second: `txn-${one.credits}`,
        amount: totalOf(one),
        discount: 0,
      })),
    ...allocations,
  ];
  const documentItem = (one: Document): Item => ({
    transaction: `txn-${one.id}`,
    side: sideOf(one.kind),
    contact: one.contact,
    kind: itemKind(one.kind),
    invoice: one.id,
    number: one.number,
    description: "",
    date: one.date,
    dueDate: isCredit(one.kind) ? null : (one.dueDate ?? one.date),
    amount: isCredit(one.kind) ? -totalOf(one) : totalOf(one),
    money: null,
    currency: one.currency,
  });
  const paymentItem = (one: Payment): Item => ({
    transaction: one.transaction,
    side: paymentSide(one.kind),
    contact: one.contact,
    kind: settlesOwed(one.kind) ? "payment" : "refund",
    invoice: null,
    number: one.number,
    description: one.description || contactOf(one.contact).name,
    date: one.date,
    dueDate: null,
    amount: settlesOwed(one.kind) ? -(one.amount + one.beyond) : one.amount + one.beyond,
    money: one.account,
    currency: one.currency,
  });
  const items = (): Item[] => [
    ...documents.filter((one) => one.state !== "draft" && posts(one.kind)).map(documentItem),
    ...payments.map(paymentItem),
  ];
  /** What is set against an item, leaving out a payment being changed. */
  const allocatedTo = (transaction: string, except?: string) =>
    allAllocations()
      .filter((one) => one.first === transaction || one.second === transaction)
      .filter((one) => except === undefined || (one.first !== except && one.second !== except))
      .reduce((sum, one) => sum + one.amount, 0);
  const openOfItem = (item: Item, except?: string) =>
    item.amount - Math.sign(item.amount) * allocatedTo(item.transaction, except);
  /** What is still open on a document: below nought where it is owed the other way round, as on
   * one that came to less than nothing. A draft's is its whole total. */
  const openOf = (document: Document) =>
    !posts(document.kind)
      ? 0
      : document.state === "draft"
        ? totalOf(document)
        : (isCredit(document.kind) ? -1 : 1) * openOfItem(documentItem(document));

  /** A quote past the date it is good until, not yet answered. */
  const expired = (document: Document) =>
    document.kind === "quote" &&
    document.state === "issued" &&
    document.dueDate !== null &&
    document.dueDate < TODAY;
  const overdue = (document: Document) =>
    expired(document) ||
    (posts(document.kind) &&
      !isCredit(document.kind) &&
      document.state === "issued" &&
      openOf(document) > 0 &&
      (document.dueDate ?? "") < TODAY);
  /** Whether a document is money owed that falls due within the week, or is overdue. */
  const dueSoon = (document: Document) => {
    if (!posts(document.kind) || document.state !== "issued") {
      return false;
    }
    const item = documentItem(document);
    return openOfItem(item) > 0 && item.dueDate !== null && item.dueDate <= WEEK_ON;
  };
  const nextNumber = (kind: InvoiceKind, date: string) => {
    const prefix = `${prefixOf(kind)}-${date.slice(0, 4)}-`;
    const given = documents.filter((one) => one.number.startsWith(prefix)).length;
    return `${prefix}${String(given + 1).padStart(4, "0")}`;
  };

  const itemView = (item: Item, except?: string): OpenItemView => {
    const open = openOfItem(item, except);
    const late = open > 0 && item.dueDate !== null && item.dueDate < TODAY;
    return {
      transaction: item.transaction,
      account: owedAccount(item.side, item.currency),
      contact: item.contact,
      contactName: contactOf(item.contact).name,
      kind: item.kind,
      invoice: item.invoice,
      number: item.number,
      description: item.description,
      date: item.date,
      dueDate: item.dueDate,
      currency: item.currency ?? usd,
      amount: text(item.amount),
      open: text(open),
      overdue: late,
      daysOverdue: late && item.dueDate !== null ? daysBetween(item.dueDate, TODAY) : 0,
      money: item.money === null ? null : moneyRef(item.money),
    };
  };

  /** What is set against an item, each as the other item it pairs it with. */
  const settledFor = (transaction: string): SettledView[] => {
    const all = items();
    return allAllocations()
      .filter((one) => one.first === transaction || one.second === transaction)
      .flatMap((one) => {
        const other = one.first === transaction ? one.second : one.first;
        const found = all.find((item) => item.transaction === other);
        return found
          ? [
              {
                allocation: one.id,
                transaction: other,
                invoice: found.invoice,
                kind: found.kind,
                number: found.number,
                date: found.date,
                amount: text(one.amount),
              },
            ]
          : [];
      });
  };

  // --- jobs and costs charged on -------------------------------------------------------

  const linkOf = (other: Document): InvoiceLink => ({
    id: other.id,
    kind: other.kind,
    state: other.state,
    number: other.number,
    date: other.date,
    total: text(totalOf(other)),
  });
  const findJob = (reference: string) => {
    const found = jobs.find((one) => one.id === reference || one.number === reference);
    if (!found) {
      throw failure("job.not_found", { reference });
    }
    return found;
  };
  const jobLink = (jobId: string | null | undefined): JobLink | null => {
    const found = jobs.find((one) => one.id === jobId);
    return found ? { id: found.id, number: found.number, name: found.name } : null;
  };
  /** The invoice whose line charges a cost on, if one does. */
  const chargerOf = (lineId: string) =>
    documents.find((one) => one.lines.some((other) => other.charges === lineId)) ?? null;
  /** The bill a line is on. */
  const billOf = (lineId: string) =>
    documents.find((one) => one.lines.some((other) => other.id === lineId)) ?? null;
  /** Costs on entered bills waiting to be charged on to a customer. */
  const costsFor = (contact?: string): CostView[] =>
    documents
      .filter((one) => (one.kind === "bill" || one.kind === "voucher") && one.state === "issued")
      .flatMap((bill) =>
        bill.lines
          .filter((one) => one.chargeTo !== "" && (!contact || one.chargeTo === contact))
          .filter((one) => chargerOf(one.id) === null)
          .map((one) => ({
            line: one.id,
            bill: linkOf(bill),
            supplierName: contactOf(bill.contact).name,
            contact: { id: one.chargeTo, name: contactOf(one.chargeTo).name },
            job: jobLink(one.job),
            description: one.description,
            quantity: one.quantity === "" ? "1" : one.quantity,
            unit: one.unit,
            net: text(amountOf(one)),
            currency: bill.currency ?? usd,
          })),
      );
  /** How many costs wait for a draft invoice's customer: in its currency, or in any other. */
  const costsCounted = (document: Document, inItsOwn: boolean) =>
    document.kind === "invoice" && document.state === "draft"
      ? costsFor(document.contact).filter(
          (cost) => (cost.currency.id === (document.currency ?? usd).id) === inItsOwn,
        ).length
      : 0;
  /** Documents for a job: named on them, or on one of their lines. */
  const documentsOf = (job: Job) =>
    documents.filter(
      (one) => one.job === job.id || one.lines.some((other) => other.job === job.id),
    );
  const figuresOf = (job: Job) => {
    let income = 0;
    let costs = 0;
    const others = new Set<string>();
    for (const one of documentsOf(job).filter(
      (other) => other.state === "issued" && posts(other.kind),
    )) {
      for (const other of one.lines) {
        if ((other.job === "" ? one.job : other.job) !== job.id) {
          continue;
        }
        if (one.currency) {
          others.add(one.id);
        } else if (one.kind === "invoice") {
          income += amountOf(other);
        } else if (one.kind === "credit_note") {
          income -= amountOf(other);
        } else if (one.kind === "bill" || one.kind === "voucher") {
          costs += amountOf(other);
        }
      }
    }
    return {
      income: text(income),
      costs: text(costs),
      margin: text(income - costs),
      otherCurrencies: others.size,
    };
  };
  const jobSummary = (job: Job): JobSummary => ({
    id: job.id,
    number: job.number,
    name: job.name,
    contact: job.contact,
    contactName: contactOf(job.contact).name,
    reference: job.reference,
    rate: job.rate,
    open: job.open,
    figures: figuresOf(job),
    costsWaiting: costsFor().filter((cost) => cost.job?.id === job.id).length,
  });
  const jobPage = (job: Job): JobPage => ({
    id: job.id,
    number: job.number,
    name: job.name,
    contact: contactOf(job.contact),
    reference: job.reference,
    rate: job.rate,
    notes: job.notes,
    open: job.open,
    currency: usd,
    figures: figuresOf(job),
    documents: documentsOf(job)
      .sort((a, b) => b.date.localeCompare(a.date))
      .map((one) => summary(one)),
    costsWaiting: costsFor().filter((cost) => cost.job?.id === job.id),
    uses: documentsOf(job).length,
  });

  const summary = (document: Document): InvoiceSummary => ({
    id: document.id,
    kind: document.kind,
    state: document.state,
    number: document.number,
    theirNumber: document.theirNumber,
    date: document.date,
    dueDate: document.state === "draft" || isCredit(document.kind) ? null : document.dueDate,
    contact: document.contact,
    contactName: contactOf(document.contact).name,
    currency: document.currency ?? usd,
    total: text(totalOf(document)),
    open: text(openOf(document)),
    overdue: overdue(document),
    sent: document.sends.length > 0,
  });

  const paymentSummary = (one: Payment): PaymentSummary => {
    const item = paymentItem(one);
    return {
      transaction: one.transaction,
      kind: one.kind,
      date: one.date,
      contact: one.contact,
      contactName: contactOf(one.contact).name,
      number: one.number,
      description: item.description,
      account: moneyRef(one.account),
      currency: one.currency ?? usd,
      amount: text(one.amount + one.beyond),
      settled: settledFor(one.transaction),
      unallocated: text(Math.abs(openOfItem(item))),
    };
  };

  const page = (document: Document): InvoicePage => {
    const total = text(totalOf(document));
    const link = (other: Document) => ({
      id: other.id,
      kind: other.kind,
      state: other.state,
      number: other.number,
      date: other.date,
      total: text(totalOf(other)),
    });
    const credits = document.credits ? documents.find((one) => one.id === document.credits) : null;
    const role = sideOf(document.kind) === "sales" ? "receivable" : "payable";
    return {
      id: document.id,
      kind: document.kind,
      state: document.state,
      number: document.number,
      theirNumber: document.theirNumber,
      contact: contactOf(document.contact),
      date: document.date,
      supplyDate: null,
      dueDate: isCredit(document.kind) ? null : (document.dueDate ?? document.date),
      dueTyped: document.dueDate,
      currency: document.currency ?? usd,
      pricesIncludeTax: document.pricesIncludeTax,
      terms: null,
      termsName: "",
      orderRef: document.orderRef,
      buyerRef: document.buyerRef,
      notes: document.notes,
      memo: document.memo,
      lines: document.lines.map((one) => {
        const charger = chargerOf(one.id);
        const bill = one.charges ? billOf(one.charges) : null;
        const cost = bill?.lines.find((other) => other.id === one.charges);
        return {
          id: one.id,
          description: one.description,
          quantity: one.quantity === "" ? "1" : one.quantity,
          price: one.price,
          unit: one.unit,
          discount: one.discount,
          account: null,
          taxCode:
            one.taxCode === ""
              ? null
              : { id: `code-${one.taxCode}`, code: one.taxCode, name: one.taxCode },
          periodFrom: one.periodFrom ?? null,
          periodTo: one.periodTo ?? null,
          amount: text(amountOf(one)),
          net: text(amountOf(one)),
          card: one.card,
          job: jobLink(one.job),
          chargeTo:
            one.chargeTo === "" ? null : { id: one.chargeTo, name: contactOf(one.chargeTo).name },
          chargedBy: charger ? linkOf(charger) : null,
          charges:
            bill && cost
              ? {
                  line: cost.id,
                  bill: linkOf(bill),
                  supplierName: contactOf(bill.contact).name,
                  net: text(amountOf(cost)),
                }
              : null,
        };
      }),
      taxes: document.taxes ?? [],
      countryVat: countryVatOf(document, document.rate),
      net: text(netOf(document)),
      tax: text(taxOf(document)),
      rounding: "0.00",
      total,
      open: document.state === "draft" ? "0.00" : text(openOf(document)),
      credits: credits ? link(credits) : null,
      creditedBy: documents.filter((one) => one.credits === document.id).map(link),
      transaction: document.state === "draft" ? null : `txn-${document.id}`,
      account: document.state === "draft" ? null : account(role),
      document: null,
      sends: document.sends.map((one) => ({ ...one })),
      documentFormat: options.formatOf?.(document.contact) ?? "pdf",
      createdAt: `${document.date}T09:00:00Z`,
      makes:
        document.state === "draft" && document.kind !== "quote"
          ? makes(sideOf(document.kind), document.currency ?? usd)
          : null,
      issuedAt: document.state === "draft" ? null : `${document.date}T09:00:00Z`,
      settledBy: document.state === "draft" ? [] : settledFor(`txn-${document.id}`),
      problems:
        document.state !== "draft"
          ? []
          : document.lines.length === 0
            ? [failure("invoice.no_lines")]
            : document.currency && document.date < RATES_FROM
              ? [
                  failure("invoice.rate", {
                    from: document.currency.code,
                    to: usd.code,
                    date: document.date,
                  }),
                ]
              : [],
      job: jobLink(document.job),
      quote: document.quote ? linkOf(find(document.quote)) : null,
      invoicedBy: documents.filter((one) => one.quote === document.id).map(linkOf),
      expired: expired(document),
      schedule: document.repeats?.schedule ?? null,
      repeatIssues: document.repeats?.issues ?? false,
      costsWaiting: costsCounted(document, true),
      costsElsewhere: costsCounted(document, false),
    };
  };

  /** Refuses a document that cannot be made into an e-invoice of a format, as the engine does.
   * Of what each format needs, the stand-in knows only XRechnung's buyer reference, which an
   * issued document keeps as it was issued with it. */
  const checkEinvoice = (document: Document, format: InvoiceFormat) => {
    if (format === "pdf") {
      return;
    }
    if (document.kind !== "invoice" && document.kind !== "credit_note") {
      throw failure("invoice.kind", { kind: document.kind });
    }
    if (document.state === "draft") {
      throw failure("invoice.not_issued");
    }
    if (format === "xrechnung" && document.buyerRef.trim() === "") {
      throw failure("einvoice.missing", {
        format,
        kind: document.kind,
        fields: "",
        kept: "buyer_reference",
      });
    }
  };

  const issue = (document: Document, sales: boolean) => {
    if (document.state !== "draft") {
      throw failure("invoice.not_draft", { number: document.number });
    }
    if (document.lines.length === 0) {
      throw failure("invoice.no_lines");
    }
    if ((sideOf(document.kind) === "sales") !== sales) {
      throw failure("invoice.kind", { kind: sales ? "sales" : "purchases" });
    }
    document.number = nextNumber(document.kind, document.date);
    document.state = "issued";
    // A quote is good until a date only where one is typed.
    if (posts(document.kind)) {
      document.dueDate = document.dueDate ?? document.date;
    }
    const detail = `${document.number}, ${contactOf(document.contact).name}`;
    action = {
      command: document.kind === "quote" ? "quote.issue" : sales ? "invoice.issue" : "bill.post",
      detail,
      asks: false,
    };
    return { id: document.id, number: document.number, transaction: `txn-${document.id}` };
  };

  // --- payments ---------------------------------------------------------------------------

  /** Every currency something is owed in, the book's first. */
  const currenciesOwed = (): CommodityView[] => {
    const found = new Map([[usd.id, usd]]);
    for (const { currency } of items()) {
      if (currency) {
        found.set(currency.id, currency);
      }
    }
    return [...found.values()];
  };
  /** The account for what is owed in a currency, where nothing has been yet: it is made with
   * the first document or payment in it, and till then its path stands for its id. */
  const makes = (side: InvoiceSide, currency: CommodityView): AccountRef | null => {
    if (currenciesOwed().some((one) => one.id === currency.id)) {
      return null;
    }
    const account = owedAccount(side, currency);
    return { ...account, id: account.path };
  };
  /** The same account, made or still to be. */
  const owedIn = (side: InvoiceSide, currency: CommodityView) =>
    makes(side, currency) ?? owedAccount(side, currency);
  /** The currency a contact usually pays in. */
  const usualOf = (contact: string) =>
    (contact === "contact-bakery" ? options.usuallyIn : undefined) ?? usd;
  /** The currency of a receivable or payable account, by the account's id. */
  const currencyOf = (side: InvoiceSide, id: string | undefined, contact: string) =>
    [usualOf(contact), ...currenciesOwed()].find((one) => owedIn(side, one).id === id);
  /** The rate a payment's money goes at, where what it settles is in another currency: the one
   * typed; with nothing said, its own, where it is being changed and has one; or the price
   * list's on the day. */
  const rateOf = (
    money: CommodityView,
    owed: CommodityView,
    date: string,
    typed: string | undefined,
    editing: Payment | undefined,
  ): string | null => {
    if (money.id === owed.id) {
      return null;
    }
    if (typed) {
      if (!(Number(typed) > 0)) {
        throw failure("price.invalid");
      }
      return typed;
    }
    if (typed === undefined && editing?.rate && (editing.currency ?? usd).id === owed.id) {
      return editing.rate;
    }
    if (date < RATES_FROM) {
      throw failure("invoice.rate", { from: money.code, to: owed.code, date });
    }
    return money.id === usd.id ? RATE_ABROAD : RATE_HOME;
  };
  const at = (rate: string | null, figure: number) =>
    rate === null ? figure : Math.round(figure * Number(rate));
  /** The VAT of an invoice in another currency, in the book's: at a rate typed or the price
   * list's, or why it is left out. Nothing where there is no rate. */
  const countryVatOf = (document: Document, typed: string | undefined): CountryVat | null => {
    const { vat } = options;
    if (vat === undefined || !document.currency || sideOf(document.kind) !== "sales") {
      return null;
    }
    if (typeof vat !== "number") {
      return document.kind === "quote" ? null : { type: "leftOut", ...vat };
    }
    if (!posts(document.kind) || (!typed && document.date < RATES_FROM)) {
      return null;
    }
    const rate = rateOf(document.currency, usd, document.date, typed, undefined) ?? "1";
    return {
      type: "stated",
      currency: usd,
      amount: text(at(rate, Math.round((netOf(document) * vat) / 100))),
      rate: { from: document.currency.code, to: usd.code, rate },
    };
  };
  /** A currency by its code, as a document keeps it: nothing for the book's own. */
  const currencyNamed = (code: string): CommodityView | undefined =>
    code === usd.code
      ? undefined
      : { id: code.toLowerCase(), kind: "currency", code, name: code, scale: 2 };
  /** The money that is worth so much, and never a cent less. */
  const moneyFor = (rate: string | null, figure: number) => {
    const near = rate === null ? figure : Math.round(figure / Number(rate));
    return at(rate, near) < figure ? near + 1 : near;
  };

  /** A payment as the engine proposes it: what it can settle, and how much of each. */
  const draftOf = (query: PaymentDraftQuery): PaymentDraftView => {
    const contact = contactOf(query.contact);
    const side = paymentSide(query.kind);
    const editing =
      query.transaction === undefined
        ? undefined
        : payments.find((one) => one.transaction === query.transaction);
    if (query.transaction !== undefined && !editing) {
      throw failure("payment.not_found");
    }
    const date = query.date ?? editing?.date ?? TODAY;
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) {
      throw failure("transaction.invalid_date", { text: date });
    }
    // A payment settles what is owed; a refund pays back a credit.
    const toward = settlesOwed(query.kind) ? 1 : -1;
    const first = (item: Item) => (query.items.includes(item.transaction) ? 0 : 1);
    const about = {
      contact,
      kind: query.kind,
      date,
      account: moneyRef(query.account ?? editing?.account ?? "Assets:Checking"),
      accounts: [...MONEY, ...(options.lateIn ? [MONEY_ABROAD] : [])].map(moneyRef),
      number: editing?.number ?? "",
      description: editing?.description ?? "",
      discountAccount: null,
      writeOffAccount: options.writesOff
        ? { id: WRITE_OFFS, path: WRITE_OFFS, kind: "expense" as const, commodity: usd }
        : null,
    };
    // Where it cannot be with the contact at all, nothing more is worked out.
    const misfit = misfitOf(contact, query.kind);
    if (misfit) {
      return {
        ...about,
        amount: "",
        worth: null,
        owedAccount: null,
        makes: null,
        currency: null,
        owedAccounts: [],
        items: [],
        onAccount: "",
        writeOff: "",
        rate: null,
        problem: misfit,
      };
    }
    const everything = items()
      .filter(
        (item) =>
          item.contact === contact.id &&
          item.side === side &&
          item.transaction !== query.transaction,
      )
      .map((item) => ({ item, settleable: toward * openOfItem(item, query.transaction) }))
      .filter((one) => one.settleable > 0)
      .sort(
        (a, b) =>
          first(a.item) - first(b.item) ||
          (a.item.dueDate ?? a.item.date).localeCompare(b.item.dueDate ?? b.item.date) ||
          a.item.date.localeCompare(b.item.date),
      );
    // One payment settles items in one account, so in one currency: the one asked for; its own,
    // where it is being changed; an item's that was asked for; or else the contact's usual one
    // or, with nothing open in that, another.
    const own = editing && (editing.currency ?? usd);
    const asked = everything.find((one) => query.items.includes(one.item.transaction));
    const openIn = (currency: CommodityView) =>
      everything.filter((one) => (one.item.currency ?? usd).id === currency.id);
    const usual = usualOf(contact.id);
    const currencies = [
      usual,
      ...currenciesOwed().filter(
        (one) => one.id !== usual.id && (one.id === own?.id || openIn(one).length > 0),
      ),
    ];
    const owed =
      currencyOf(side, query.owedAccount, contact.id) ??
      own ??
      (asked && (asked.item.currency ?? usd)) ??
      currencies.find((one) => openIn(one).length > 0) ??
      usual;
    const candidates = openIn(owed);
    const { account } = about;
    // What is wrong with the rate or the write-off is said beside the rest.
    let problem: ErrorReport | null = null;
    let rate: string | null = null;
    try {
      rate = rateOf(account.commodity, owed, date, query.rate, editing);
    } catch (thrown) {
      problem = thrown as ErrorReport;
    }
    const rated = problem === null;
    const discountOf = (item: Item, settleable: number) => {
      const document =
        item.invoice === null ? undefined : documents.find((one) => one.id === item.invoice);
      if (!document?.discount || !settlesOwed(query.kind) || date > document.discount.until) {
        return { amount: 0, until: null };
      }
      return {
        amount: Math.round((settleable * document.discount.percent) / 100),
        until: document.discount.until,
      };
    };

    const shares = new Map<string, { share: number; take: boolean }>();
    // The money: as said, or as it moved, for a payment being changed. While that is the same,
    // for a payment of the same kind and what is owed in the same currency, what it wrote off
    // stands too. One moved to another currency brings its money with it, and nothing of what it
    // settled.
    const moved = editing && (editing.moved ?? editing.amount);
    const given = query.amount === undefined ? moved : (cents(query.amount) ?? 0);
    const before = editing?.kind === query.kind && own?.id === owed.id ? editing : undefined;
    const same = given === moved ? before : undefined;
    const wroteOff = same?.writeOff ?? 0;
    let writeOff =
      query.writeOff === undefined ? wroteOff : query.writeOff === "" ? 0 : cents(query.writeOff);
    if (writeOff === null || (writeOff < 0 && writeOff !== wroteOff)) {
      problem ??= failure("payment.amount", { why: "write_off" });
      writeOff = 0;
    }
    let paid = given ?? null;
    let worth: number | null = null;
    if (paid === null) {
      // No money said: the items asked for, or everything, in full, with any discount earned.
      let sum = 0;
      const chosen = candidates.filter((one) => query.items.includes(one.item.transaction));
      for (const one of chosen.length > 0 ? chosen : candidates) {
        const discount = discountOf(one.item, one.settleable).amount;
        shares.set(one.item.transaction, { share: one.settleable, take: discount > 0 });
        sum += one.settleable - discount;
      }
      if (rated) {
        paid = moneyFor(rate, Math.max(sum - writeOff, 0));
        worth = at(rate, paid);
      }
    } else if (rated) {
      worth = at(rate, paid);
      const settled = new Map(
        allocations.flatMap((one) =>
          one.first === before?.transaction
            ? [[one.second, one] as const]
            : one.second === before?.transaction
              ? [[one.first, one] as const]
              : [],
        ),
      );
      // What it settles with what is written off: what is asked for first, or else what a
      // payment being changed settled, and then the rest; but for one whose money is the same,
      // with nothing asked for, only what it settled.
      const asks = candidates.some((one) => query.items.includes(one.item.transaction));
      const comesFirst = ({ item: { transaction } }: { item: Item }) =>
        asks ? query.items.includes(transaction) : settled.has(transaction);
      const among = [candidates.filter(comesFirst)];
      if (!same || asks) {
        among.push(candidates.filter((one) => !comesFirst(one)));
      }
      if (same && !asks && worth === same.amount && writeOff === wroteOff) {
        // A change opens with what the payment was recorded with.
        for (const [other, one] of settled) {
          shares.set(other, { share: one.amount, take: one.discount > 0 });
        }
      } else {
        // Of each, an item it matches exactly first, with its discount or without, then the
        // oldest due.
        let left = worth + writeOff;
        const discounted = (one: { item: Item; settleable: number }) =>
          one.settleable - discountOf(one.item, one.settleable).amount;
        for (const items of among) {
          if (left <= 0) {
            break;
          }
          const exact =
            items.find((one) => discounted(one) === left) ??
            items.find((one) => one.settleable === left);
          if (exact) {
            const { item, settleable } = exact;
            shares.set(item.transaction, { share: settleable, take: settleable !== left });
            break;
          }
          for (const one of items) {
            if (left <= 0) {
              break;
            }
            const asks = discounted(one);
            const take = asks < one.settleable && left >= asks;
            const share = take ? one.settleable : Math.min(left, one.settleable);
            shares.set(one.item.transaction, { share, take });
            left -= take ? asks : share;
          }
        }
      }
    }

    let shared = 0;
    let discounts = 0;
    const draftItems: PaymentDraftItem[] = candidates.map((one) => {
      const discount = discountOf(one.item, one.settleable);
      const chosen = shares.get(one.item.transaction);
      if (chosen) {
        shared += chosen.share;
        discounts += chosen.take ? discount.amount : 0;
      }
      return {
        item: itemView(one.item, query.transaction),
        settleable: text(one.settleable),
        share: chosen ? text(chosen.share) : "",
        discount: discount.amount > 0 ? text(discount.amount) : "",
        discountUntil: discount.until,
        takeDiscount: chosen?.take ?? false,
      };
    });
    return {
      ...about,
      amount: paid === null ? "" : text(paid),
      worth: worth === null ? null : text(worth),
      owedAccount: owedIn(side, owed),
      makes: makes(side, owed),
      currency: owed,
      owedAccounts: currencies.map((one) => ({
        account: owedIn(side, one),
        items: openIn(one).length,
      })),
      items: draftItems,
      onAccount: worth === null ? "" : text(worth + discounts + writeOff - shared),
      writeOff: writeOff === 0 ? "" : text(writeOff),
      rate,
      problem,
    };
  };

  /** Records a payment, or changes one, with what it settles, as the engine checks it. */
  const record = (command: RecordPayment, editing?: Payment): Payment => {
    const contact = contactOf(command.contact);
    const misfit = misfitOf(contact, command.kind);
    if (misfit) {
      throw misfit;
    }
    const moved = cents(command.amount);
    if (moved === null || moved <= 0) {
      throw failure("payment.amount", { why: "positive" });
    }
    if (command.account.trim() === "") {
      throw failure("payment.account", { why: "money" });
    }
    const writeOff = command.writeOff.trim() === "" ? 0 : cents(command.writeOff);
    if (writeOff === null || writeOff < 0) {
      throw failure("payment.amount", { why: "write_off" });
    }
    // One recorded stays where it is.
    if (writeOff > 0 && !options.writesOff && writeOff !== editing?.writeOff) {
      throw failure("payment.account", { why: "write_off" });
    }
    const side = paymentSide(command.kind);
    const toward = settlesOwed(command.kind) ? 1 : -1;
    const owed =
      currencyOf(side, command.owedAccount, contact.id) ?? editing?.currency ?? usualOf(contact.id);
    const money = moneyRef(command.account).commodity;
    const rate = rateOf(money, owed, command.date, command.rate, editing);
    const amount = at(rate, moved);
    const transaction = editing?.transaction ?? id("txn-pay");
    const all = items();
    let shared = 0;
    let discounts = 0;
    const kept: Allocation[] = [];
    for (const share of command.shares) {
      const item = all.find((one) => one.transaction === share.item);
      const fits = item?.contact === contact.id && item.side === side;
      if (!item || !fits || (item.currency ?? usd).id !== owed.id) {
        throw failure("payment.item");
      }
      const value = cents(share.amount);
      if (value === null || value <= 0) {
        throw failure("payment.amount", { why: "share" });
      }
      const open = toward * openOfItem(item, editing?.transaction);
      if (value > open) {
        const { kind, number, date } = item;
        throw failure("payment.exceeds", { kind, number, date, open: text(open) });
      }
      const discount = share.discount === "" ? 0 : (cents(share.discount) ?? 0);
      shared += value;
      discounts += discount;
      kept.push({
        id: id("alloc"),
        first: transaction,
        second: item.transaction,
        amount: value,
        discount,
      });
    }
    if (shared > amount + discounts + writeOff) {
      throw failure("payment.shares", {
        shared: text(shared),
        paid: text(amount + discounts + writeOff),
      });
    }
    const payment: Payment = {
      transaction,
      kind: command.kind,
      contact: contact.id,
      date: command.date,
      account: command.account,
      amount,
      moved,
      rate: rate !== null && (command.rate || rate === editing?.rate) ? rate : undefined,
      beyond: discounts + writeOff,
      writeOff,
      number: command.number,
      description: command.description,
      currency: owed.id === usd.id ? undefined : owed,
    };
    payments = editing
      ? payments.map((one) => (one === editing ? payment : one))
      : [...payments, payment];
    allocations = [
      ...allocations.filter((one) => one.first !== transaction && one.second !== transaction),
      ...kept,
    ];
    return payment;
  };

  const paymentsView = (query: PaymentsQuery): PaymentsView => {
    const words = query.search
      .toLowerCase()
      .split(/\s+/)
      .filter((word) => word !== "");
    const listed = payments
      .filter((one) => !query.side || paymentSide(one.kind) === query.side)
      .filter((one) => !query.contact || one.contact === query.contact)
      .map(paymentSummary)
      .filter((one) => {
        const haystack = `${one.contactName} ${one.number} ${one.description}`.toLowerCase();
        return words.every((word) => haystack.includes(word));
      })
      .filter((one) => !query.unallocated || one.unallocated !== "0.00")
      .sort((a, b) => b.date.localeCompare(a.date));
    const month = TODAY.slice(0, 7);
    // Of every payment however the list is narrowed, with amounts in the book's currency alone.
    const thisMonth = (kind: PaymentKind) =>
      payments
        .filter((one) => one.kind === kind && one.date.startsWith(month) && !one.currency)
        .reduce((sum, one) => sum + one.amount + one.beyond, 0);
    // And those in other currencies, which the amounts leave out.
    const elsewhere = (kind: PaymentKind) =>
      payments.filter((one) => one.kind === kind && one.date.startsWith(month) && one.currency)
        .length;
    const everyWaiting = payments.map(paymentSummary).filter((one) => one.unallocated !== "0.00");
    const waiting = everyWaiting.filter((one) => one.currency.id === usd.id);
    const from = Math.min(query.offset, listed.length);
    return {
      currency: usd,
      tiles: {
        receivedThisMonth: text(thisMonth("received")),
        receivedOtherCurrencies: elsewhere("received"),
        paidThisMonth: text(thisMonth("paid")),
        paidOtherCurrencies: elsewhere("paid"),
        unallocatedCount: waiting.length,
        unallocated: text(waiting.reduce((sum, one) => sum + (cents(one.unallocated) ?? 0), 0)),
        unallocatedOtherCurrencies: everyWaiting.length - waiting.length,
      },
      matchCount: listed.length,
      offset: from,
      payments: listed.slice(from, query.limit === undefined ? undefined : from + query.limit),
    };
  };

  const contactPage = (contactId: string): ContactPageView => {
    const contact = contactOf(contactId);
    let owesYou = 0;
    let youOwe = 0;
    let late = 0;
    let lateCount = 0;
    let lateOthers = 0;
    let credit = 0;
    let creditOthers = 0;
    let owesYouOthers = 0;
    let youOweOthers = 0;
    const open: OpenItemView[] = [];
    for (const item of items()) {
      const left = item.contact === contactId ? openOfItem(item) : 0;
      if (left === 0) {
        continue;
      }
      const view = itemView(item);
      open.push(view);
      // Amounts are in the contact's own currency, here the book's: the rest are only counted.
      if (item.currency) {
        lateOthers += view.overdue ? 1 : 0;
        creditOthers += left < 0 ? 1 : 0;
        if (item.side === "sales") {
          owesYouOthers += 1;
        } else {
          youOweOthers += 1;
        }
        continue;
      }
      if (item.side === "sales") {
        owesYou += left;
      } else {
        youOwe += left;
      }
      if (left < 0) {
        credit -= left;
      }
      if (view.overdue) {
        late += left;
        lateCount += 1;
      }
    }
    const ofYear = (side: InvoiceSide) =>
      documents.filter(
        (one) =>
          one.contact === contactId &&
          one.state !== "draft" &&
          posts(one.kind) &&
          sideOf(one.kind) === side &&
          one.date.startsWith(TODAY.slice(0, 4)),
      );
    const year = (side: InvoiceSide) =>
      ofYear(side)
        .filter((one) => !one.currency)
        .reduce((sum, one) => sum + (isCredit(one.kind) ? -totalOf(one) : totalOf(one)), 0);
    const yearElsewhere = (side: InvoiceSide) => ofYear(side).filter((one) => one.currency).length;
    return {
      contact,
      currency: usd,
      tiles: {
        owesYou: text(owesYou),
        owesYouOtherCurrencies: owesYouOthers,
        youOwe: text(youOwe),
        youOweOtherCurrencies: youOweOthers,
        overdue: text(late),
        overdueCount: lateCount,
        overdueOtherCurrencies: lateOthers,
        credit: text(credit),
        creditOtherCurrencies: creditOthers,
        salesThisYear: text(year("sales")),
        salesOtherCurrencies: yearElsewhere("sales"),
        purchasesThisYear: text(year("purchases")),
        purchasesOtherCurrencies: yearElsewhere("purchases"),
      },
      openItems: open.sort((a, b) => a.date.localeCompare(b.date)),
      documents: documents
        .filter((one) => one.contact === contactId)
        .sort((a, b) => b.date.localeCompare(a.date))
        .map(summary),
      payments: payments
        .filter((one) => one.contact === contactId)
        .sort((a, b) => b.date.localeCompare(a.date))
        .map(paymentSummary),
    };
  };

  return {
    takeAction: () => {
      const taken = action;
      action = null;
      return taken;
    },
    undoSend: () => {
      for (const document of documents) {
        if (document.sends.length > 0) {
          document.sends.pop();
          return;
        }
      }
    },
    overview: () => {
      let owedToYou = 0;
      let late = 0;
      let youOwe = 0;
      let owedLate = 0;
      let owedSoon = 0;
      let owedToYouOthers = 0;
      let youOweOthers = 0;
      let overdueInvoices = 0;
      let billsDue = 0;
      for (const document of documents.filter((one) => one.state !== "draft")) {
        const item = documentItem(document);
        const left = openOfItem(item);
        if (left === 0) {
          continue;
        }
        const due = left > 0 ? item.dueDate : null;
        if (document.kind === "invoice" && due !== null && due < TODAY) {
          overdueInvoices += 1;
        }
        if (document.kind === "bill" && dueSoon(document)) {
          billsDue += 1;
        }
        // What waits to be done is counted in any currency; amounts are in the book's alone,
        // with how many they leave out.
        if (document.currency) {
          if (item.side === "sales") {
            owedToYouOthers += 1;
          } else {
            youOweOthers += 1;
          }
          continue;
        }
        if (item.side === "sales") {
          owedToYou += left;
          late += due !== null && due < TODAY ? left : 0;
        } else {
          youOwe += left;
          owedLate += due !== null && due < TODAY ? left : 0;
          owedSoon += due !== null && due >= TODAY && due <= WEEK_ON ? left : 0;
        }
      }
      const draftsOf = (side: InvoiceSide) =>
        documents.filter((one) => one.state === "draft" && sideOf(one.kind) === side).length;
      return {
        figures: {
          owedToYou: text(owedToYou),
          owedToYouOtherCurrencies: owedToYouOthers,
          overdue: text(late),
          youOwe: text(youOwe),
          youOweOtherCurrencies: youOweOthers,
          youOweOverdue: text(owedLate),
          dueSoon: text(owedSoon),
        },
        overdueInvoices,
        billsDue,
        salesDrafts: draftsOf("sales"),
        purchaseDrafts: draftsOf("purchases"),
        unallocatedPayments: payments.filter((one) => openOfItem(paymentItem(one)) !== 0).length,
      };
    },
    dispatch: (command) => {
      switch (command.type) {
        case "saveInvoice": {
          const contact = contactOf(command.contact);
          const role =
            sideOf(command.kind) === "sales"
              ? "customer"
              : command.kind === "voucher"
                ? "employee"
                : "supplier";
          if (!contact[role]) {
            throw failure("invoice.contact", { name: contact.name, role });
          }
          for (const [index, given] of command.lines.entries()) {
            if (given.price.trim() === "" || Number.isNaN(Number(given.price))) {
              throw failure("invoice.line", { line: String(index + 1), why: "price" });
            }
            // As the engine: the days a line was for cannot end before they begin.
            if (given.periodFrom && given.periodTo && given.periodTo < given.periodFrom) {
              throw failure("invoice.line", { line: String(index + 1), why: "period" });
            }
          }
          const credited = command.credits ? find(command.credits) : null;
          const lines: Line[] =
            credited && command.lines.length === 0 && !command.id
              ? credited.lines.map((one) => ({ ...one, id: id("line") }))
              : command.lines.map((one) => ({ ...one, id: one.id ?? id("line") }));
          // Costs charged on come after the lines, at what they cost and the markup given.
          for (const cost of command.costs) {
            const found = costsFor(contact.id).find((one) => one.line === cost.line);
            if (!found) {
              throw failure("invoice.line", { line: String(lines.length + 1), why: "cost" });
            }
            const markup = cost.markup === "" ? 0 : Number(cost.markup);
            lines.push({
              ...line(found.description, "1", (Number(found.net) * (1 + markup / 100)).toFixed(2)),
              charges: found.line,
            });
          }
          // As the engine: a credit is in the currency of what it credits, and anything else in
          // the one asked for, or as it was. A cost goes only on an invoice in its own.
          const currency = credited
            ? credited.currency
            : command.currency
              ? currencyNamed(command.currency)
              : command.id
                ? find(command.id).currency
                : undefined;
          for (const [index, given] of lines.entries()) {
            const bill = given.charges ? billOf(given.charges) : null;
            if (bill && bill.currency?.id !== currency?.id) {
              throw failure("invoice.line", { line: String(index + 1), why: "cost" });
            }
          }
          const job = command.job === "" ? null : findJob(command.job).id;
          if (command.id) {
            const existing = find(command.id);
            if (existing.state !== "draft") {
              throw failure("invoice.not_draft", { number: existing.number });
            }
            Object.assign(existing, {
              date: command.date ?? existing.date,
              dueDate: command.dueDate ?? null,
              theirNumber: command.theirNumber,
              orderRef: command.orderRef,
              buyerRef: command.buyerRef,
              notes: command.notes,
              memo: command.memo,
              currency,
              pricesIncludeTax: command.pricesIncludeTax ?? existing.pricesIncludeTax,
              lines,
              job,
            });
            action = { command: "invoice.save", detail: contact.name, asks: false };
            return { type: "invoiceSaved", id: existing.id };
          }
          const document: Document = {
            id: id("doc"),
            kind: command.kind,
            state: "draft",
            contact: contact.id,
            date: command.date ?? TODAY,
            dueDate: command.dueDate ?? null,
            number: "",
            theirNumber: command.theirNumber,
            orderRef: command.orderRef,
            buyerRef: command.buyerRef,
            notes: command.notes,
            memo: command.memo,
            currency,
            // As the engine: a credit gives its prices as what it credits does.
            pricesIncludeTax: command.pricesIncludeTax ?? credited?.pricesIncludeTax ?? false,
            credits: credited?.id ?? null,
            lines,
            sends: [],
            job: job ?? credited?.job ?? null,
          };
          documents.push(document);
          action = { command: "invoice.save", detail: contact.name, asks: false };
          return { type: "invoiceSaved", id: document.id };
        }
        case "deleteInvoice": {
          const document = find(command.id);
          if (document.state !== "draft") {
            throw failure("invoice.not_draft", { number: document.number });
          }
          if (document.number !== "") {
            throw failure("invoice.numbered", { number: document.number });
          }
          documents.splice(documents.indexOf(document), 1);
          return { type: "invoiceDeleted", id: document.id };
        }
        case "issueInvoice":
        case "issueQuote": {
          const document = find(command.id);
          if (document.kind === "quote") {
            const issued = issue(document, true);
            return { type: "quoteIssued", id: issued.id, number: issued.number };
          }
          document.rate = command.type === "issueInvoice" ? command.rate : undefined;
          return { type: "invoiceIssued", ...issue(document, true) };
        }
        case "acceptQuote":
        case "declineQuote": {
          const quote = find(command.id);
          if (quote.kind !== "quote") {
            throw failure("invoice.kind", { kind: "a quote" });
          }
          if (quote.state !== "issued") {
            throw failure("quote.not_open", { number: quote.number, state: quote.state });
          }
          const accepted = command.type === "acceptQuote";
          quote.state = accepted ? "accepted" : "declined";
          const detail = `${quote.number}, ${contactOf(quote.contact).name}`;
          action = { command: accepted ? "quote.accept" : "quote.decline", detail, asks: false };
          return accepted
            ? { type: "quoteAccepted", id: quote.id }
            : { type: "quoteDeclined", id: quote.id };
        }
        case "quoteToInvoice": {
          const quote = find(command.id);
          const live = documents.some((one) => one.quote === quote.id && one.state !== "cancelled");
          if (quote.state !== "accepted" || live) {
            throw failure("quote.not_open", {
              number: quote.number,
              state: live ? "invoiced" : quote.state,
            });
          }
          const invoice: Document = {
            ...quote,
            id: id("doc"),
            kind: "invoice",
            state: "draft",
            date: TODAY,
            dueDate: null,
            number: "",
            lines: quote.lines.map((one) => ({ ...one, id: id("line") })),
            sends: [],
            quote: quote.id,
          };
          documents.push(invoice);
          action = { command: "quote.convert", detail: quote.number, asks: false };
          return { type: "quoteConverted", id: invoice.id };
        }
        case "repeatInvoice": {
          const source = find(command.id);
          if (source.kind !== "invoice" && source.kind !== "template") {
            throw failure("invoice.kind", { kind: "an invoice" });
          }
          const template: Document =
            source.kind === "template"
              ? source
              : {
                  ...source,
                  id: id("doc"),
                  kind: "template",
                  state: "draft",
                  number: "",
                  lines: source.lines.map((one) => ({ ...one, id: id("line") })),
                  sends: [],
                };
          template.repeats = {
            schedule: source.repeats?.schedule ?? null,
            issues: command.issue,
          };
          if (template !== source) {
            documents.push(template);
          }
          action = {
            command: "invoice.repeat",
            detail: contactOf(source.contact).name,
            asks: false,
          };
          return {
            type: "invoiceRepeated",
            schedule: `schedule-${template.id}`,
            template: template.id,
          };
        }
        case "saveJob": {
          if (command.name.trim() === "") {
            throw failure("job.name_required");
          }
          if (command.id) {
            const job = findJob(command.id);
            Object.assign(job, {
              name: command.name.trim(),
              number: command.number.trim() || job.number,
              reference: command.reference,
              rate: command.rate,
              notes: command.notes,
              open: command.open,
            });
            action = { command: "job.save", detail: `${job.number} ${job.name}`, asks: false };
            return { type: "jobSaved", id: job.id };
          }
          const contact = contactOf(command.contact);
          const job: Job = {
            id: id("job"),
            contact: contact.id,
            number: command.number.trim() || `J-${String(jobs.length + 1).padStart(4, "0")}`,
            name: command.name.trim(),
            reference: command.reference,
            rate: command.rate,
            notes: command.notes,
            open: command.open,
          };
          jobs = [...jobs, job];
          action = { command: "job.save", detail: `${job.number} ${job.name}`, asks: false };
          return { type: "jobSaved", id: job.id };
        }
        case "deleteJob": {
          const job = findJob(command.id);
          const uses = documentsOf(job).length;
          if (uses > 0) {
            throw failure("job.in_use", { job: `${job.number} ${job.name}`, uses: String(uses) });
          }
          jobs = jobs.filter((one) => one.id !== job.id);
          action = { command: "job.delete", detail: `${job.number} ${job.name}`, asks: false };
          return { type: "jobDeleted", id: job.id };
        }
        case "postBill":
          return { type: "billPosted", ...issue(find(command.id), false) };
        case "markSent": {
          const document = find(command.id);
          if (document.state === "draft") {
            throw failure("invoice.not_issued");
          }
          document.sends.push({
            at: TONIGHT,
            how: "marked",
            format: "",
            note: command.note,
            copy: null,
          });
          action = {
            command: "invoice.mark_sent",
            detail: `${document.number}, ${contactOf(document.contact).name}`,
            asks: true,
          };
          return { type: "invoiceMarkedSent", id: document.id };
        }
        case "saveInvoiceFile": {
          const document = find(command.id);
          if (sideOf(document.kind) !== "sales") {
            throw failure("invoice.kind", { kind: document.kind });
          }
          if (document.state === "draft") {
            throw failure("invoice.not_issued");
          }
          checkEinvoice(document, command.format);
          const file = FILES[command.format];
          const fileName = `${document.number}.${file.extension}`;
          const copy: DocumentSummary = {
            id: `copy-${document.id}-${command.format}`,
            title: fileName,
            kind: document.kind === "credit_note" ? "credit_note" : "invoice",
            state: "filed",
            mediaType: file.mediaType,
          };
          document.sends.push({
            at: TONIGHT,
            how: "saved",
            format: command.format,
            note: "",
            copy,
          });
          action = {
            command: "invoice.save_file",
            detail: `${document.number}, ${contactOf(document.contact).name}`,
            asks: true,
          };
          return {
            type: "invoiceFileSaved",
            id: document.id,
            copy: copy.id,
            fileName,
            mediaType: file.mediaType,
          };
        }
        case "setTemplate": {
          const given = command.template;
          if (!given) {
            if (template !== null) {
              template = null;
              action = { command: "template.built_in", detail: command.kind, asks: false };
            }
            return { type: "templateSet", kind: command.kind, fileName: null };
          }
          const content = given.content.replace(/^\uFEFF/, "");
          if (content.trim() === "") {
            throw failure("print.template", { detail: "the file is empty" });
          }
          if (content.includes("#broken")) {
            throw failure("print.template", { detail: "line 3: unknown variable: broken" });
          }
          template = { fileName: given.fileName, addedAt: TONIGHT, content };
          action = { command: "template.set", detail: given.fileName, asks: false };
          return { type: "templateSet", kind: command.kind, fileName: given.fileName };
        }
        case "cancelInvoice": {
          const document = find(command.id);
          document.state = "cancelled";
          const credit: Document = {
            ...document,
            id: id("doc"),
            kind: "credit_note",
            state: "issued",
            date: command.date ?? TODAY,
            number: nextNumber("credit_note", command.date ?? TODAY),
            credits: document.id,
            sends: [],
          };
          documents.push(credit);
          return {
            type: "invoiceCancelled",
            id: credit.id,
            number: credit.number,
            transaction: `txn-${credit.id}`,
          };
        }
        case "reopenBill": {
          const document = find(command.id);
          if (allocatedTo(`txn-${document.id}`) > 0) {
            throw failure("bill.allocated", { number: document.number });
          }
          const charging = documents.find(
            (one) =>
              one.kind === "invoice" &&
              (one.state === "draft" || one.state === "issued") &&
              one.lines.some((line) => document.lines.some((cost) => cost.id === line.charges)),
          );
          if (charging) {
            throw failure("bill.charged", {
              number: charging.number,
              draft: String(charging.state === "draft"),
            });
          }
          document.state = "draft";
          return { type: "billReopened", id: document.id };
        }
        case "recordPayment": {
          const { type: _type, ...input } = command;
          const payment = record(input);
          action = {
            command: "payment.record",
            detail: `${contactOf(payment.contact).name}, ${text(payment.amount)}`,
            asks: false,
          };
          return { type: "paymentRecorded", id: payment.transaction };
        }
        case "editPayment": {
          const editing = payments.find((one) => one.transaction === command.transaction);
          if (!editing) {
            throw failure("payment.not_found");
          }
          const payment = record(command.payment, editing);
          action = {
            command: "payment.edit",
            detail: `${contactOf(payment.contact).name}, ${text(payment.amount)}`,
            asks: false,
          };
          return { type: "paymentEdited", id: payment.transaction };
        }
        case "allocate": {
          const all = items();
          const from = all.find((one) => one.transaction === command.from);
          if (!from) {
            throw failure("payment.item");
          }
          let left = Math.abs(openOfItem(from));
          const kept: Allocation[] = [];
          for (const share of command.to) {
            const item = all.find((one) => one.transaction === share.item);
            if (!item || item.contact !== from.contact || item.side !== from.side) {
              throw failure("allocation.contact_mismatch");
            }
            const value = cents(share.amount) ?? 0;
            const open = Math.abs(openOfItem(item));
            if (value <= 0 || value > open || value > left) {
              throw failure("allocation.exceeds");
            }
            left -= value;
            kept.push({
              id: id("alloc"),
              first: from.transaction,
              second: item.transaction,
              amount: value,
              discount: 0,
            });
          }
          allocations = [...allocations, ...kept];
          action = {
            command: "allocation.set",
            detail: `${from.number || from.description}, ${contactOf(from.contact).name}`,
            asks: false,
          };
          return { type: "allocated", count: kept.length };
        }
        case "unallocate": {
          for (const allocation of command.ids) {
            if (allocation.startsWith("alloc-doc")) {
              const credit = documents.find((one) => `alloc-${one.id}` === allocation);
              throw failure("allocation.kept", { number: credit?.number ?? "" });
            }
            if (!allocations.some((one) => one.id === allocation)) {
              throw failure("allocation.not_found");
            }
          }
          const before = allocations.length;
          allocations = allocations.filter((one) => !command.ids.includes(one.id));
          action = { command: "allocation.release", detail: command.ids.join(", "), asks: false };
          return { type: "unallocated", count: before - allocations.length };
        }
        default:
          return null;
      }
    },
    query: (query) => {
      switch (query.type) {
        case "invoices": {
          const words = query.search
            .toLowerCase()
            .split(/\s+/)
            .filter((word) => word !== "");
          const listed = documents
            .filter((one) => sideOf(one.kind) === query.side)
            .filter((one) => !query.kind || one.kind === query.kind)
            .filter((one) => !query.state || one.state === query.state)
            // A quote past its day has expired, which owes nothing.
            .filter((one) => !query.overdue || (posts(one.kind) && overdue(one)))
            .filter((one) => !query.due || dueSoon(one))
            .filter((one) => {
              const haystack =
                `${one.number} ${one.theirNumber} ${contactOf(one.contact).name}`.toLowerCase();
              return words.every((word) => haystack.includes(word));
            })
            .sort((a, b) => b.date.localeCompare(a.date));
          const everyIssued = documents.filter(
            (one) => sideOf(one.kind) === query.side && one.state === "issued",
          );
          const issued = everyIssued.filter((one) => !one.currency);
          // How many issued in other currencies an amount leaves out.
          const elsewhere = (counts: (one: Document) => boolean) =>
            everyIssued.filter((one) => one.currency && counts(one)).length;
          const sum = (chosen: Document[]) =>
            text(chosen.reduce((all, one) => all + openOf(one), 0));
          const late = issued.filter(overdue);
          const quotes = documents.filter((one) => one.kind === "quote");
          const everyWaiting = quotes.filter((one) => one.state === "issued" && !expired(one));
          const waiting = everyWaiting.filter((one) => !one.currency);
          // An accepted quote waits to be invoiced until a draft or issued invoice names it.
          const everyToInvoice = quotes.filter(
            (one) =>
              one.state === "accepted" &&
              !documents.some(
                (made) =>
                  made.quote === one.id && (made.state === "draft" || made.state === "issued"),
              ),
          );
          const toInvoice = everyToInvoice.filter((one) => !one.currency);
          const totals = (chosen: Document[]) =>
            text(chosen.reduce((all, one) => all + totalOf(one), 0));
          const from = Math.min(query.offset, listed.length);
          return {
            type: "invoices",
            side: query.side,
            currency: usd,
            tiles: {
              open: sum(issued),
              openOtherCurrencies: elsewhere((one) => openOf(one) !== 0),
              overdue: sum(late),
              overdueCount: late.length,
              overdueOtherCurrencies: everyIssued.filter((one) => one.currency && overdue(one))
                .length,
              thisMonth: text(
                issued
                  .filter((one) => one.date.startsWith(TODAY.slice(0, 7)))
                  .reduce((all, one) => all + totalOf(one), 0),
              ),
              thisMonthOtherCurrencies: elsewhere((one) => one.date.startsWith(TODAY.slice(0, 7))),
              // Of the whole side however its list is narrowed, or of quotes where they are listed.
              drafts: documents.filter(
                (one) =>
                  sideOf(one.kind) === query.side &&
                  (query.kind !== "quote" || one.kind === "quote") &&
                  one.state === "draft",
              ).length,
              dueSoon: sum(
                issued.filter(
                  (one) =>
                    openOf(one) > 0 &&
                    (one.dueDate ?? "") >= TODAY &&
                    (one.dueDate ?? "") <= WEEK_ON,
                ),
              ),
              dueSoonOtherCurrencies: elsewhere(
                (one) =>
                  openOf(one) > 0 && (one.dueDate ?? "") >= TODAY && (one.dueDate ?? "") <= WEEK_ON,
              ),
              toReimburse: sum(issued.filter((one) => one.kind === "voucher")),
              toReimburseOtherCurrencies: elsewhere(
                (one) => openOf(one) !== 0 && one.kind === "voucher",
              ),
              waiting: totals(waiting),
              waitingCount: waiting.length,
              waitingOtherCurrencies: everyWaiting.length - waiting.length,
              toInvoice: totals(toInvoice),
              toInvoiceCount: toInvoice.length,
              toInvoiceOtherCurrencies: everyToInvoice.length - toInvoice.length,
              expiredCount: quotes.filter(expired).length,
            },
            matchCount: listed.length,
            offset: from,
            invoices: listed
              .slice(from, query.limit === undefined ? undefined : from + query.limit)
              .map(summary),
          };
        }
        case "invoice":
          return { type: "invoice", ...page(find(query.id)) };
        case "invoiceFile": {
          const document = find(query.id);
          if (document.kind === "bill" || document.kind === "supplier_credit") {
            throw failure("invoice.kind", { kind: document.kind });
          }
          checkEinvoice(document, query.format);
          const file = FILES[query.format];
          const name =
            document.state === "draft"
              ? `Draft ${contactOf(document.contact).name}`
              : document.number;
          return {
            type: "invoiceFile",
            fileName: `${name}.${file.extension}`,
            mediaType: file.mediaType,
            content: btoa(
              query.format === "xrechnung"
                ? `<rsm:CrossIndustryInvoice>${document.number}</rsm:CrossIndustryInvoice>`
                : `%PDF-stand-in ${document.number}`,
            ),
          };
        }
        case "template":
          return {
            type: "template",
            kind: query.kind,
            own: template,
            builtIn: "// The template Grev comes with, as the stand-in has it.\n",
          };
        case "invoicePreview": {
          const document = find(query.id);
          const total = text(totalOf(document));
          const side = sideOf(document.kind);
          const currency = document.currency ?? usd;
          const signed = (figure: string, credit: boolean) => (credit ? `-${figure}` : figure);
          // A quote posts nothing.
          const owed = posts(document.kind) ? owedIn(side, currency) : null;
          // What is in another currency than the book's goes at a rate.
          let rate: string | null = null;
          let problem = document.lines.length === 0 ? failure("invoice.no_lines") : null;
          try {
            rate = rateOf(currency, usd, document.date, query.rate || undefined, undefined);
          } catch (thrown) {
            problem = thrown as ErrorReport;
          }
          const stopped = problem !== null;
          return {
            type: "invoicePreview",
            id: document.id,
            kind: document.kind,
            number: nextNumber(document.kind, document.date),
            date: document.date,
            dueDate: posts(document.kind) ? document.date : document.dueDate,
            total,
            currency,
            makes: owed && !stopped ? makes(side, currency) : null,
            posting:
              owed && !stopped
                ? [
                    {
                      account: owed,
                      value: signed(total, side === "purchases"),
                      quantity: null,
                      memo: "",
                    },
                    {
                      account: {
                        id: "acc-design",
                        path: side === "sales" ? "Income:Design" : "Expenses:Materials",
                        kind: side === "sales" ? "income" : "expense",
                        commodity: usd,
                      },
                      value: signed(total, side === "sales"),
                      quantity:
                        rate === null
                          ? null
                          : signed(text(at(rate, totalOf(document))), side === "sales"),
                      memo: "",
                    },
                  ]
                : [],
            datedBefore: null,
            rate,
            countryVat: stopped ? null : countryVatOf(document, query.rate || undefined),
            problem,
          };
        }
        case "openItems":
          return {
            type: "openItems",
            on: query.on ?? TODAY,
            items: items()
              .filter((item) => !query.contact || item.contact === query.contact)
              .filter((item) => !query.side || item.side === query.side)
              .filter((item) => query.settled || openOfItem(item) !== 0)
              .sort((a, b) => a.date.localeCompare(b.date))
              .map((item) => itemView(item)),
          };
        case "paymentDraft":
          return { type: "paymentDraft", ...draftOf(query) };
        case "payments":
          return { type: "payments", ...paymentsView(query) };
        case "contactPage":
          return { type: "contactPage", ...contactPage(query.id) };
        case "jobs": {
          const words = query.search
            .toLowerCase()
            .split(/\s+/)
            .filter((word) => word !== "");
          const theirs = jobs.filter((job) => !query.contact || job.contact === query.contact);
          return {
            type: "jobs",
            currency: usd,
            // Of every job, however the list is narrowed.
            tiles: {
              open: theirs.filter((job) => job.open).length,
              closed: theirs.filter((job) => !job.open).length,
              costsWaiting: costsFor(query.contact).length,
              costsWithoutJob: costsFor(query.contact).filter((cost) => !cost.job).length,
            },
            jobs: theirs
              .filter((job) => query.closed || job.open)
              .filter((job) => {
                const haystack =
                  `${job.number} ${job.name} ${job.reference} ${contactOf(job.contact).name}`.toLowerCase();
                return words.every((word) => haystack.includes(word));
              })
              .map(jobSummary),
          };
        }
        case "job":
          return { type: "job", ...jobPage(findJob(query.id)) };
        case "costsToCharge":
          return {
            type: "costsToCharge",
            costs: costsFor(query.contact)
              .filter((cost) => !query.job || cost.job?.id === query.job)
              .filter((cost) => !query.currency || cost.currency.code === query.currency),
          };
        default:
          return null;
      }
    },
  };
}
