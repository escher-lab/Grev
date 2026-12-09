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
  DocumentFormat,
  DocumentSummary,
  ErrorReport,
  InvoiceFormat,
  InvoiceKind,
  InvoiceLineInput,
  InvoicePage,
  InvoiceSentView,
  InvoiceSide,
  InvoiceState,
  InvoiceSummary,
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
  SettledView,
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
  /** An early-payment discount its terms give: so many percent off, if paid by a day. */
  discount?: { percent: number; until: string };
}

/** A payment recorded: the money that moved, and what it settled beyond it. */
interface Payment {
  transaction: string;
  kind: PaymentKind;
  contact: string;
  date: string;
  /** The money account, by path. */
  account: string;
  /** What moved through it, in cents. */
  amount: number;
  /** Discounts taken and a difference written off, in cents. */
  beyond: number;
  number: string;
  description: string;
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
}

/** What the Overview says of the business. */
export interface BusinessAtAGlance {
  figures: OverviewBusiness;
  overdueInvoices: number;
  billsDue: number;
  drafts: number;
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

const SALES: InvoiceKind[] = ["invoice", "credit_note"];

function sideOf(kind: InvoiceKind): InvoiceSide {
  return SALES.includes(kind) ? "sales" : "purchases";
}

function prefixOf(kind: InvoiceKind): string {
  switch (kind) {
    case "invoice":
      return "INV";
    case "credit_note":
      return "CN";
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

export function fakeInvoices(
  usd: CommodityView,
  contacts: () => ContactSummary[],
  account: (role: "receivable" | "payable") => AccountRef | null,
  options: {
    seeded: boolean;
    /** Whether the bakery has paid the November invoice, with 50.00 over left on account,
     * and Northmill has been paid part of its bill. */
    payments?: boolean;
    /** What a contact takes their documents as; PDF where not said. */
    formatOf?: (contactId: string) => DocumentFormat;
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
      memo: "",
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
    commodity: usd,
  });
  const owedAccount = (side: InvoiceSide): AccountRef =>
    account(side === "sales" ? "receivable" : "payable") ?? {
      id: `acc-${side}`,
      path: side,
      kind: side === "sales" ? "asset" : "liability",
      commodity: usd,
    };
  const totalOf = (document: Document) =>
    document.lines.reduce((sum, one) => sum + amountOf(one), 0);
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
    kind: one.kind,
    invoice: one.id,
    number: one.number,
    description: "",
    date: one.date,
    dueDate: isCredit(one.kind) ? null : (one.dueDate ?? one.date),
    amount: isCredit(one.kind) ? -totalOf(one) : totalOf(one),
    money: null,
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
  });
  const items = (): Item[] => [
    ...documents.filter((one) => one.state !== "draft").map(documentItem),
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
  /** What is still open on a document, as a positive figure; a draft's whole total. */
  const openOf = (document: Document) =>
    document.state === "draft" ? totalOf(document) : Math.abs(openOfItem(documentItem(document)));

  const overdue = (document: Document) =>
    !isCredit(document.kind) &&
    document.state === "issued" &&
    openOf(document) > 0 &&
    (document.dueDate ?? "") < TODAY;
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
      account: owedAccount(item.side),
      contact: item.contact,
      contactName: contactOf(item.contact).name,
      kind: item.kind,
      invoice: item.invoice,
      number: item.number,
      description: item.description,
      date: item.date,
      dueDate: item.dueDate,
      currency: usd,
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
    currency: usd,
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
      currency: usd,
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
      currency: usd,
      pricesIncludeTax: document.pricesIncludeTax,
      terms: null,
      termsName: "",
      orderRef: document.orderRef,
      buyerRef: document.buyerRef,
      notes: document.notes,
      memo: document.memo,
      lines: document.lines.map((one) => ({
        id: one.id,
        description: one.description,
        quantity: one.quantity === "" ? "1" : one.quantity,
        price: one.price,
        unit: one.unit,
        discount: one.discount,
        account: null,
        taxCode: null,
        periodFrom: null,
        periodTo: null,
        amount: text(amountOf(one)),
        net: text(amountOf(one)),
        card: one.card,
      })),
      taxes: [],
      net: total,
      tax: "0.00",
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
      issuedAt: document.state === "draft" ? null : `${document.date}T09:00:00Z`,
      settledBy: document.state === "draft" ? [] : settledFor(`txn-${document.id}`),
      problems:
        document.state === "draft" && document.lines.length === 0
          ? [failure("invoice.no_lines")]
          : [],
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
    document.dueDate = document.dueDate ?? document.date;
    const detail = `${document.number}, ${contactOf(document.contact).name}`;
    action = { command: sales ? "invoice.issue" : "bill.post", detail, asks: false };
    return { id: document.id, number: document.number, transaction: `txn-${document.id}` };
  };

  // --- payments ---------------------------------------------------------------------------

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
    // A payment settles what is owed; a refund pays back a credit.
    const toward = settlesOwed(query.kind) ? 1 : -1;
    const first = (item: Item) => (query.items.includes(item.transaction) ? 0 : 1);
    const candidates = items()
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
    let amount = 0;
    if (editing && query.amount === undefined) {
      // A change opens with what the payment was recorded with.
      amount = editing.amount;
      for (const one of allocations) {
        if (one.first === editing.transaction || one.second === editing.transaction) {
          const other = one.first === editing.transaction ? one.second : one.first;
          shares.set(other, { share: one.amount, take: one.discount > 0 });
        }
      }
    } else if (query.amount === undefined) {
      // No money said: the items asked for, or everything, in full, with any discount earned.
      const chosen =
        query.items.length > 0
          ? candidates.filter((one) => query.items.includes(one.item.transaction))
          : candidates;
      for (const one of chosen) {
        const discount = discountOf(one.item, one.settleable).amount;
        shares.set(one.item.transaction, { share: one.settleable, take: discount > 0 });
        amount += one.settleable - discount;
      }
    } else {
      // The money said: an item it matches exactly first, then the oldest due.
      amount = cents(query.amount) ?? 0;
      const exact = candidates.find(
        (one) =>
          one.settleable === amount ||
          one.settleable - discountOf(one.item, one.settleable).amount === amount,
      );
      if (exact) {
        const discount = discountOf(exact.item, exact.settleable).amount;
        shares.set(exact.item.transaction, {
          share: exact.settleable,
          take: discount > 0 && exact.settleable - discount === amount,
        });
      } else {
        let left = amount;
        for (const one of candidates) {
          if (left <= 0) {
            break;
          }
          const discount = discountOf(one.item, one.settleable).amount;
          if (discount > 0 && left >= one.settleable - discount) {
            shares.set(one.item.transaction, { share: one.settleable, take: true });
            left -= one.settleable - discount;
          } else {
            const share = Math.min(left, one.settleable);
            shares.set(one.item.transaction, { share, take: false });
            left -= share;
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
      contact,
      kind: query.kind,
      date,
      account: moneyRef(query.account ?? editing?.account ?? "Assets:Checking"),
      accounts: MONEY.map(moneyRef),
      amount: text(amount),
      owedAccount: account(side === "sales" ? "receivable" : "payable"),
      currency: usd,
      items: draftItems,
      onAccount: text(amount + discounts - shared),
      number: editing?.number ?? "",
      description: editing?.description ?? "",
      writeOff: "",
      rate: null,
      discountAccount: null,
      writeOffAccount: null,
      problem: null,
    };
  };

  /** Records a payment, or changes one, with what it settles, as the engine checks it. */
  const record = (command: RecordPayment, editing?: Payment): Payment => {
    const contact = contactOf(command.contact);
    const amount = cents(command.amount);
    if (amount === null || amount <= 0) {
      throw failure("payment.amount", { why: "positive" });
    }
    if (command.account.trim() === "") {
      throw failure("payment.account", { why: "money" });
    }
    const writeOff = command.writeOff.trim() === "" ? 0 : cents(command.writeOff);
    if (writeOff === null || writeOff < 0) {
      throw failure("payment.amount", { why: "write_off" });
    }
    const side = paymentSide(command.kind);
    const toward = settlesOwed(command.kind) ? 1 : -1;
    const transaction = editing?.transaction ?? id("txn-pay");
    const all = items();
    let shared = 0;
    let discounts = 0;
    const kept: Allocation[] = [];
    for (const share of command.shares) {
      const item = all.find((one) => one.transaction === share.item);
      if (!item || item.contact !== contact.id || item.side !== side) {
        throw failure("payment.item");
      }
      const value = cents(share.amount);
      if (value === null || value <= 0) {
        throw failure("payment.amount", { why: "share" });
      }
      const open = toward * openOfItem(item, editing?.transaction);
      if (value > open) {
        throw failure("payment.exceeds", { number: item.number, open: text(open) });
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
      beyond: discounts + writeOff,
      number: command.number,
      description: command.description,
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
      .sort((a, b) => b.date.localeCompare(a.date));
    const month = TODAY.slice(0, 7);
    const thisMonth = (kind: PaymentKind) =>
      payments
        .filter((one) => one.kind === kind && one.date.startsWith(month))
        .reduce((sum, one) => sum + one.amount + one.beyond, 0);
    const waiting = payments.map(paymentSummary).filter((one) => one.unallocated !== "0.00");
    return {
      currency: usd,
      tiles: {
        receivedThisMonth: text(thisMonth("received")),
        paidThisMonth: text(thisMonth("paid")),
        unallocatedCount: waiting.length,
        unallocated: text(waiting.reduce((sum, one) => sum + (cents(one.unallocated) ?? 0), 0)),
      },
      payments: listed,
    };
  };

  const contactPage = (contactId: string): ContactPageView => {
    const contact = contactOf(contactId);
    let owesYou = 0;
    let youOwe = 0;
    let late = 0;
    let lateCount = 0;
    let credit = 0;
    const open: OpenItemView[] = [];
    for (const item of items()) {
      const left = item.contact === contactId ? openOfItem(item) : 0;
      if (left === 0) {
        continue;
      }
      const view = itemView(item);
      open.push(view);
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
    const year = (side: InvoiceSide) =>
      documents
        .filter(
          (one) =>
            one.contact === contactId &&
            one.state !== "draft" &&
            sideOf(one.kind) === side &&
            one.date.startsWith(TODAY.slice(0, 4)),
        )
        .reduce((sum, one) => sum + (isCredit(one.kind) ? -totalOf(one) : totalOf(one)), 0);
    return {
      contact,
      currency: usd,
      tiles: {
        owesYou: text(owesYou),
        youOwe: text(youOwe),
        overdue: text(late),
        overdueCount: lateCount,
        credit: text(credit),
        salesThisYear: text(year("sales")),
        purchasesThisYear: text(year("purchases")),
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
      let dueSoon = 0;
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
        if (document.kind === "bill" && due !== null && due <= WEEK_ON) {
          billsDue += 1;
        }
        if (item.side === "sales") {
          owedToYou += left;
          late += due !== null && due < TODAY ? left : 0;
        } else {
          youOwe += left;
          owedLate += due !== null && due < TODAY ? left : 0;
          dueSoon += due !== null && due >= TODAY && due <= WEEK_ON ? left : 0;
        }
      }
      return {
        figures: {
          owedToYou: text(owedToYou),
          overdue: text(late),
          youOwe: text(youOwe),
          youOweOverdue: text(owedLate),
          dueSoon: text(dueSoon),
        },
        overdueInvoices,
        billsDue,
        drafts: documents.filter((one) => one.state === "draft").length,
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
          }
          const credited = command.credits ? find(command.credits) : null;
          const lines: Line[] =
            credited && command.lines.length === 0 && !command.id
              ? credited.lines.map((one) => ({ ...one, id: id("line") }))
              : command.lines.map((one) => ({ ...one, id: one.id ?? id("line") }));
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
              pricesIncludeTax: command.pricesIncludeTax ?? existing.pricesIncludeTax,
              lines,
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
            pricesIncludeTax: command.pricesIncludeTax ?? false,
            credits: credited?.id ?? null,
            lines,
            sends: [],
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
          return { type: "invoiceIssued", ...issue(find(command.id), true) };
        case "postBill":
          return { type: "billPosted", ...issue(find(command.id), false) };
        case "markSent": {
          const document = find(command.id);
          if (document.state === "draft") {
            throw failure("invoice.not_issued");
          }
          document.sends.push({
            at: `${TODAY}T10:00:00Z`,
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
            at: `${TODAY}T11:00:00Z`,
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
          template = { fileName: given.fileName, addedAt: `${TODAY}T12:00:00Z`, content };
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
            .filter((one) => {
              const haystack =
                `${one.number} ${one.theirNumber} ${contactOf(one.contact).name}`.toLowerCase();
              return words.every((word) => haystack.includes(word));
            })
            .sort((a, b) => b.date.localeCompare(a.date));
          const issued = documents.filter(
            (one) => sideOf(one.kind) === query.side && one.state === "issued",
          );
          const sum = (chosen: Document[]) =>
            text(chosen.reduce((all, one) => all + openOf(one), 0));
          const late = issued.filter(overdue);
          return {
            type: "invoices",
            side: query.side,
            currency: usd,
            tiles: {
              open: sum(issued),
              overdue: sum(late),
              overdueCount: late.length,
              thisMonth: text(
                issued
                  .filter((one) => one.date.startsWith(TODAY.slice(0, 7)))
                  .reduce((all, one) => all + totalOf(one), 0),
              ),
              drafts: documents.filter(
                (one) => sideOf(one.kind) === query.side && one.state === "draft",
              ).length,
              dueSoon: sum(
                issued.filter(
                  (one) => (one.dueDate ?? "") >= TODAY && (one.dueDate ?? "") <= WEEK_ON,
                ),
              ),
              toReimburse: sum(issued.filter((one) => one.kind === "voucher")),
            },
            invoices: listed.map(summary),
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
            builtIn: "// The template Books comes with, as the stand-in has it.\n",
          };
        case "invoicePreview": {
          const document = find(query.id);
          const total = text(totalOf(document));
          const role = sideOf(document.kind) === "sales" ? "receivable" : "payable";
          const owed = account(role);
          return {
            type: "invoicePreview",
            id: document.id,
            kind: document.kind,
            number: nextNumber(document.kind, document.date),
            date: document.date,
            dueDate: document.date,
            total,
            currency: usd,
            posting: owed
              ? [
                  {
                    account: owed,
                    value: role === "receivable" ? total : `-${total}`,
                    quantity: null,
                    memo: "",
                  },
                ]
              : [],
            datedBefore: null,
            rate: null,
            problem: document.lines.length === 0 ? failure("invoice.no_lines") : null,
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
        default:
          return null;
      }
    },
  };
}
