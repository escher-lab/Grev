// A stand-in for the engine's business documents: drafts, invoices and credit notes issued,
// bills and vouchers entered, kept in memory with a few made up to begin with. Figures are
// worked out simply, in cents; the real engine's rules are tested in Rust.

import type {
  AccountRef,
  Answer,
  Command,
  CommodityView,
  ContactSummary,
  ErrorReport,
  InvoiceKind,
  InvoiceLineInput,
  InvoicePage,
  InvoiceSide,
  InvoiceState,
  InvoiceSummary,
  Outcome,
  Query,
  Reversible,
} from "../engine";

/** The day the stand-in counts from. */
const TODAY = "2027-01-15";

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
  sends: { at: string; note: string }[];
}

export interface FakeInvoices {
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
  /** What the latest command did, for Undo to say, once. */
  takeAction: () => Reversible | null;
  /** Takes back the latest send, as undo does. */
  undoSend: () => void;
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

const text = (value: number) => (value / 100).toFixed(2);

function amountOf(line: InvoiceLineInput): number {
  const quantity = line.quantity === "" ? 1 : Number(line.quantity);
  const discount = line.discount === "" ? 0 : Number(line.discount);
  return Math.round(quantity * Number(line.price || "0") * (1 - discount / 100) * 100);
}

export function fakeInvoices(
  usd: CommodityView,
  contacts: () => ContactSummary[],
  account: (role: "receivable" | "payable") => AccountRef | null,
  options: { seeded: boolean },
): FakeInvoices {
  let made = 0;
  const id = (prefix: string) => {
    made += 1;
    return `${prefix}-${made}`;
  };
  let action: Reversible | null = null;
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
  const totalOf = (document: Document) =>
    document.lines.reduce((sum, one) => sum + amountOf(one), 0);
  const openOf = (document: Document) => {
    if (document.state === "cancelled") {
      return 0;
    }
    const credited = documents
      .filter((one) => one.credits === document.id && one.state === "issued")
      .reduce((sum, one) => sum + totalOf(one), 0);
    return totalOf(document) - credited;
  };
  // A credit is never due, as the engine says.
  const isCredit = (kind: InvoiceKind) => kind === "credit_note" || kind === "supplier_credit";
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
      sends: document.sends.map((one) => ({
        at: one.at,
        how: "marked",
        format: "",
        note: one.note,
      })),
      createdAt: `${document.date}T09:00:00Z`,
      issuedAt: document.state === "draft" ? null : `${document.date}T09:00:00Z`,
      problems:
        document.state === "draft" && document.lines.length === 0
          ? [failure("invoice.no_lines")]
          : [],
    };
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
          document.sends.push({ at: `${TODAY}T10:00:00Z`, note: command.note });
          action = {
            command: "invoice.mark_sent",
            detail: `${document.number}, ${contactOf(document.contact).name}`,
            asks: true,
          };
          return { type: "invoiceMarkedSent", id: document.id };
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
          document.state = "draft";
          return { type: "billReopened", id: document.id };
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
                  (one) => (one.dueDate ?? "") >= TODAY && (one.dueDate ?? "") <= "2027-01-22",
                ),
              ),
              toReimburse: sum(issued.filter((one) => one.kind === "voucher")),
            },
            invoices: listed.map(summary),
          };
        }
        case "invoice":
          return { type: "invoice", ...page(find(query.id)) };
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
        default:
          return null;
      }
    },
  };
}
