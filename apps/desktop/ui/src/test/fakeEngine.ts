// A stand-in for the engine, for tests of the interface alone.
//
// It answers with fixed data and records what it was asked to do. The real engine's
// behaviour is tested in Rust; these tests are about what the interface shows and sends.
// Its ledger is just enough for the register: three transactions in Checking, which can be
// posted to, changed, cleared and deleted. An account's register can show the accounts below
// it too, and keep only the dates and words its filter asks for. Its accounts can be added,
// renamed, closed, opened again and deleted.

import type {
  AccountKind,
  AccountRef,
  AccountsView,
  AccountUseCount,
  AccountUsesView,
  AccountView,
  Answer,
  BookChanged,
  BookView,
  ChartChoice,
  Command,
  CommodityView,
  ContactSummary,
  CurrencyChoice,
  DocumentFormat,
  ErrorReport,
  HistoryView,
  ImportOutcome,
  InvoiceFormat,
  Outcome,
  Query,
  ReconcileState,
  ReconcileView,
  RegisterQuery,
  RegisterRow,
  RegisterView,
  ReportFileQuery,
  Session,
  TemplateKind,
  TransactionHistoryView,
  TransactionView,
  Transport,
  UndoState,
  VatLeftOut,
} from "../engine";
import { Engine } from "../engine";
import { canonical, toMinor } from "../format/entry";
import { type BackupOptions, type FakeBackups, fakeBackups } from "./fakeBackups";
import { fakeBudgets } from "./fakeBudgets";
import { fakeBusiness } from "./fakeBusiness";
import { fakeBusinessReports } from "./fakeBusinessReports";
import { fakeDocuments } from "./fakeDocuments";
import { type ExportOptions, type FakeExport, fakeExport } from "./fakeExport";
import { fakeInbox } from "./fakeInbox";
import { fakeInvest } from "./fakeInvest";
import { fakeInvestmentReports } from "./fakeInvestmentReports";
import { type FakePlaces, fakePlaces, type PlaceOptions } from "./fakePlaces";
import { fakeReports } from "./fakeReports";
import { fakeSchedules, repeatingInvoice } from "./fakeSchedules";
import { fakeTrades } from "./fakeTrades";
import { type FakeUpdates, fakeUpdates, type UpdateOptions } from "./fakeUpdates";

export const USD: CommodityView = {
  id: "usd",
  kind: "currency",
  code: "USD",
  name: "US dollar",
  scale: 2,
};

const EUR: CommodityView = { id: "eur", kind: "currency", code: "EUR", name: "Euro", scale: 2 };

function account(
  path: string,
  kind: AccountKind,
  balance: string,
  extra: Partial<AccountView> = {},
): AccountView {
  const names = path.split(":");
  const name = names[names.length - 1] ?? path;
  return {
    id: path,
    parentId: names.length > 1 ? names.slice(0, -1).join(":") : null,
    name,
    path,
    code: null,
    kind,
    commodity: USD,
    placeholder: false,
    hidden: false,
    listed: true,
    depth: names.length - 1,
    hasChildren: false,
    balance,
    total: balance,
    worth: null,
    ...extra,
  };
}

const group = { placeholder: true, hasChildren: true } as const;

/** A small chart: one overdrawn account, one in euros, and a group that mixes currencies. */
export const ACCOUNTS: AccountsView = {
  baseCurrency: USD,
  totals: { assets: "1450.00", liabilities: "80.00", netWorth: "1370.00", accountsLeftOut: 1 },
  accounts: [
    account("Assets", "asset", "0.00", { ...group, total: null }),
    account("Assets:Checking", "asset", "1500.00", { code: "1010" }),
    account("Assets:Cash", "asset", "-50.00"),
    account("Assets:Euro account", "asset", "100.00", { commodity: EUR }),
    account("Liabilities", "liability", "0.00", { ...group, total: "80.00" }),
    account("Liabilities:Credit card", "liability", "80.00"),
    account("Expenses", "expense", "0.00", { ...group, total: "134.20" }),
    account("Expenses:Groceries", "expense", "54.20"),
    account("Expenses:Dining out", "expense", "80.00"),
  ],
};

/** Two accounts that were closed: one with nothing in it, and one that money was spent through. */
const CLOSED: readonly AccountView[] = [
  account("Assets:Old savings", "asset", "0.00", { hidden: true, listed: false }),
  account("Expenses:Cinema", "expense", "36.00", { hidden: true, listed: false }),
];

/** A chart with one more account in it, after those already inside the same one. */
function withOneMore(chart: readonly AccountView[], one: AccountView): AccountView[] {
  const above = one.parentId ?? "";
  const last = chart.findLastIndex(
    (candidate) => candidate.id === above || candidate.path.startsWith(`${above}:`),
  );
  const at = above === "" || last === -1 ? chart.length : last + 1;
  return [...chart.slice(0, at), one, ...chart.slice(at)];
}

/** What a new book can begin with: far fewer accounts than the engine's own charts have. */
const CHARTS: ChartChoice[] = [
  {
    id: "household",
    accounts: [
      { name: "Assets", kind: "asset", depth: 0, placeholder: true },
      { name: "Checking", kind: "asset", depth: 1, placeholder: false },
      { name: "Expenses", kind: "expense", depth: 0, placeholder: true },
      { name: "Groceries", kind: "expense", depth: 1, placeholder: false },
    ],
  },
  {
    id: "business",
    accounts: [
      { name: "Assets", kind: "asset", depth: 0, placeholder: true },
      { name: "Accounts receivable", kind: "asset", depth: 1, placeholder: false },
      { name: "Income", kind: "income", depth: 0, placeholder: true },
      { name: "Sales", kind: "income", depth: 1, placeholder: false },
    ],
  },
];

const SHOP = { command: "transaction.post", detail: "Weekly shop", asks: false };

export const BOOK: BookView = {
  id: "book",
  name: "Household",
  baseCurrency: USD,
  path: "C:/books/household",
  schemaVersion: 2,
  accountCount: ACCOUNTS.accounts.length,
  transactionCount: 3,
  createdAt: "2026-11-16T10:00:00Z",
  undo: { undo: SHOP, redo: null },
  waitingLines: 4,
  dueSchedules: 1,
  dueAutomatic: 0,
  documentsToReview: 2,
};

const CURRENCIES: CurrencyChoice[] = [
  { code: "EUR", name: "Euro", scale: 2 },
  { code: "GBP", name: "Pound sterling", scale: 2 },
  { code: "USD", name: "US dollar", scale: 2 },
];

interface FakeSplit {
  id: string;
  account: string;
  quantity: string;
  memo: string;
  state: ReconcileState;
}

interface FakeTransaction {
  id: string;
  date: string;
  number: string | null;
  description: string;
  splits: FakeSplit[];
  /** Who it is with, where it is with a contact. */
  contact?: ContactSummary | null;
  /** In the receivable account: what is still open on it. */
  open?: string;
}

/** The account the bakery's invoice and payment go through, when the chart has it. */
const RECEIVABLE = "Assets:Accounts receivable";

/** An invoice of 850.00 to the bakery, and a payment of 500.00 towards it. */
function receivableLedger(bakery: ContactSummary | null): FakeTransaction[] {
  return [
    {
      id: "t4",
      date: "2027-01-05",
      number: "INV-2027-0001",
      description: "Design work",
      contact: bakery,
      open: "350.00",
      splits: [
        { id: "t4-a", account: RECEIVABLE, quantity: "850.00", memo: "", state: "unreconciled" },
        {
          id: "t4-b",
          account: "Income:Design work",
          quantity: "-850.00",
          memo: "",
          state: "unreconciled",
        },
      ],
    },
    {
      id: "t5",
      date: "2027-01-14",
      number: null,
      description: "Harbor Lane Bakery (made up)",
      contact: bakery,
      open: "0.00",
      splits: [
        { id: "t5-a", account: "Assets:Checking", quantity: "500.00", memo: "", state: "cleared" },
        { id: "t5-b", account: RECEIVABLE, quantity: "-500.00", memo: "", state: "unreconciled" },
      ],
    },
  ];
}

function ledger(): FakeTransaction[] {
  return [
    {
      id: "t1",
      date: "2026-11-01",
      number: "101",
      description: "Opening deposit",
      splits: [
        { id: "t1-a", account: "Assets:Checking", quantity: "1634.20", memo: "", state: "cleared" },
        {
          id: "t1-b",
          account: "Assets:Cash",
          quantity: "-1634.20",
          memo: "",
          state: "unreconciled",
        },
      ],
    },
    {
      id: "t2",
      date: "2026-11-14",
      number: null,
      description: "Weekly shop",
      splits: [
        {
          id: "t2-a",
          account: "Expenses:Groceries",
          quantity: "54.20",
          memo: "",
          state: "unreconciled",
        },
        {
          id: "t2-b",
          account: "Assets:Checking",
          quantity: "-54.20",
          memo: "",
          state: "unreconciled",
        },
      ],
    },
    {
      id: "t3",
      date: "2026-11-15",
      number: null,
      description: "Dinner",
      splits: [
        {
          id: "t3-a",
          account: "Assets:Checking",
          quantity: "-80.00",
          memo: "",
          state: "reconciled",
        },
        {
          id: "t3-b",
          account: "Expenses:Dining out",
          quantity: "80.00",
          memo: "",
          state: "unreconciled",
        },
      ],
    },
  ];
}

const minor = (decimal: string) => toMinor(decimal, 2) ?? 0n;

/**
 * The register's figures for one account, as the engine works them out: with the accounts
 * below it, a row for each of them in each transaction; with `with`, only transactions that
 * also touch one of those accounts. The filter understands `from:` and `to:`, and words.
 */
function registerOf(
  transactions: FakeTransaction[],
  query: RegisterQuery,
  chart: AccountView[] = ACCOUNTS.accounts,
): RegisterView {
  const accountId = query.account;
  const found = chart.find((candidate) => candidate.id === accountId);
  // Only the receivable account's rows say who each is with and what is still open.
  const business = accountId === RECEIVABLE;
  if (!found) {
    throw report("account.not_found", `\`${accountId}\` does not name an account`, {
      reference: accountId,
    });
  }
  const inScope = (path: string) =>
    path === accountId || (query.subaccounts && path.startsWith(`${accountId}:`));
  const ordered = [...transactions]
    .filter((transaction) => transaction.splits.some((split) => inScope(split.account)))
    .filter(
      (transaction) =>
        query.with.length === 0 ||
        transaction.splits.some((split) => query.with.includes(split.account)),
    )
    .sort((a, b) => a.date.localeCompare(b.date));
  let balance = 0n;
  let cleared = 0n;
  let reconciled = 0n;
  const rows: RegisterRow[] = [];
  for (const transaction of ordered) {
    // One row for each account in the register's scope that the transaction touches.
    const touched = [...new Set(transaction.splits.map((split) => split.account).filter(inScope))];
    for (const path of touched) {
      const own = transaction.splits.filter((split) => split.account === path);
      const amount = own.reduce((sum, split) => sum + minor(split.quantity), 0n);
      balance += amount;
      const state = own[0]?.state ?? "unreconciled";
      if (state !== "unreconciled") {
        cleared += amount;
      }
      if (state === "reconciled") {
        reconciled += amount;
      }
      const others = transaction.splits.filter((split) => split.account !== path);
      rows.push({
        transactionId: transaction.id,
        index: 0,
        date: transaction.date,
        number: transaction.number,
        description: transaction.description,
        memo: own[0]?.memo ?? "",
        amount: canonical(amount, 2),
        balance: canonical(balance, 2),
        state,
        other:
          others.length === 1 && others[0]
            ? { type: "account", id: others[0].account, path: others[0].account }
            : others.length === 0
              ? { type: "none" }
              : { type: "split", count: others.length },
        simple: true,
        documents: 0,
        account: query.subaccounts ? { id: path, path } : null,
        commodity: null,
        value: null,
        valueCurrency: null,
        price: null,
        trade: null,
        marked: false,
        converted: null,
        held: null,
        contact: transaction.contact?.id ?? null,
        contactName: transaction.contact?.name ?? "",
        open: business ? (transaction.open ?? "0.00") : null,
      });
    }
  }
  const terms = query.filter.toLowerCase().split(/\s+/).filter(Boolean);
  const from = terms.find((term) => term.startsWith("from:"))?.slice(5);
  const to = terms.find((term) => term.startsWith("to:"))?.slice(3);
  const words = terms.filter((term) => !term.startsWith("from:") && !term.startsWith("to:"));
  const kept = rows
    .filter(
      (row) =>
        (from === undefined || row.date >= from) &&
        (to === undefined || row.date <= to) &&
        words.every((word) => row.description.toLowerCase().includes(word)),
    )
    .map((row, index) => ({ ...row, index }));
  // Asked for another currency, each row is shown in it too: here at a made-up 1.08.
  const into = query.currency;
  const converting = into !== undefined && found.commodity.code !== into;
  const inUsd = (amount: bigint) => canonical((amount * 108n) / 100n, 2);
  const shownRows = converting
    ? kept.map((row) => ({ ...row, converted: inUsd(minor(row.amount)) }))
    : kept;
  return {
    account: found,
    totalCount: rows.length,
    matchCount: kept.length,
    offset: query.offset,
    rows: shownRows.slice(query.offset, query.offset + query.limit),
    balance: canonical(balance, 2),
    cleared: canonical(cleared, 2),
    reconciled: canonical(reconciled, 2),
    ignored: [],
    waiting: 0,
    subaccounts: query.subaccounts,
    with: query.with.map(refOf),
    converted: converting
      ? {
          currency: USD,
          sum: inUsd(kept.reduce((sum, row) => sum + minor(row.amount), 0n)),
          balance: inUsd(balance),
          on: query.on ?? "2026-11-21",
          missing: null,
        }
      : null,
    business,
  };
}

interface FakeReconciliation {
  id: string;
  account: string;
  statementDate: string;
  opening: string;
  closing: string;
  splits: string[];
  statement: string | null;
}

/** What reconciling an account needs, from the stand-in's ledger. */
function reconcileOf(
  transactions: FakeTransaction[],
  reconciliations: FakeReconciliation[],
  accountId: string,
  _statement: string | undefined,
): ReconcileView {
  const account = ACCOUNTS.accounts.find((candidate) => candidate.id === accountId);
  if (!account) {
    throw report("account.not_found", `\`${accountId}\` does not name an account`, {
      reference: accountId,
    });
  }
  const here = [...transactions]
    .sort((a, b) => a.date.localeCompare(b.date))
    .flatMap((transaction) =>
      transaction.splits
        .filter((split) => split.account === accountId)
        .map((split) => ({ transaction, split })),
    );
  const opening = here
    .filter(({ split }) => split.state === "reconciled")
    .reduce((sum, { split }) => sum + minor(split.quantity), 0n);
  const mine = reconciliations.filter((reconciliation) => reconciliation.account === accountId);
  return {
    account,
    opening: canonical(opening, 2),
    entries: here
      .filter(({ split }) => split.state !== "reconciled")
      .map(({ transaction, split }) => ({
        splitId: split.id,
        transactionId: transaction.id,
        date: transaction.date,
        number: transaction.number,
        description: transaction.description,
        memo: split.memo,
        amount: split.quantity,
        cleared: split.state === "cleared",
      })),
    statement: null,
    latestDate: mine[0]?.statementDate ?? null,
    reconciliations: mine.map((reconciliation, index) => ({
      id: reconciliation.id,
      statementDate: reconciliation.statementDate,
      opening: reconciliation.opening,
      closing: reconciliation.closing,
      splits: reconciliation.splits.length,
      finishedAt: "2026-11-18T12:00:00Z",
      finishedBy: "Sam on DESK",
      statementFile: reconciliation.statement ? "checking.ofx" : null,
      changed: false,
      latest: index === 0,
      document: null,
    })),
  };
}

/** An account as other answers name it. */
export const refOf = (path: string): AccountRef => refIn(ACCOUNTS.accounts, path);

function refIn(chart: readonly AccountView[], path: string): AccountRef {
  const found = chart.find((candidate) => candidate.id === path);
  if (!found) {
    throw report("account.not_found", `\`${path}\` does not name an account`, {
      reference: path,
    });
  }
  return { id: found.id, path: found.path, kind: found.kind, commodity: found.commodity };
}

function viewOf(transaction: FakeTransaction): TransactionView {
  return {
    id: transaction.id,
    date: transaction.date,
    number: transaction.number,
    description: transaction.description,
    notes: "",
    currency: USD,
    enteredAt: "2026-11-16T10:00:00Z",
    simple: true,
    splits: transaction.splits.map((split) => ({
      id: split.id,
      accountId: split.account,
      accountPath: split.account,
      commodity: USD,
      quantity: split.quantity,
      value: split.quantity,
      memo: split.memo,
      action: "",
      state: split.state,
    })),
    documents: [],
    trade: null,
    marked: false,
    held: null,
    contact: transaction.contact ?? null,
  };
}

function report(code: string, message: string, details: Record<string, string> = {}): ErrorReport {
  return { code, message, details };
}

/** What the fake's import brings across. */
export const IMPORTED: ImportOutcome["report"] = {
  source: "household.gnucash",
  format: "compressed_xml",
  commodities: 2,
  accounts: 9,
  transactions: 3,
  splits: 6,
  schedules: 0,
  budgets: 0,
  prices: 12,
  lots: 3,
  contacts: 6,
  invoices: 10,
  balancesChecked: 9,
  notes: [
    { code: "import.gains_joined", count: 2, detail: "" },
    { code: "import.imbalance", count: 1, detail: "Gift" },
    { code: "import.tax_fixed_amounts", count: 1, detail: "Recycling fees" },
  ],
};

/** A report the stand-in desktop app was asked to save as a file. */
export interface SavedFile {
  query: ReportFileQuery;
  name: string;
  label: string;
}

/** A business document the stand-in desktop app was asked to save as a file. */
export interface SavedInvoiceFile {
  id: string;
  format: InvoiceFormat;
  name: string;
  label: string;
  /** Whether the book was to keep the copy as the one sent. */
  record: boolean;
}

/** A letter the stand-in desktop app was asked to save: a statement, or a reminder sent. */
export interface SavedLetter {
  kind: "statement" | "reminder";
  /** Whose it is, by id. */
  contact: string;
  /** The dates a statement covers; the day a reminder is dated. */
  from?: string;
  to?: string;
  label: string;
}

/** A template the stand-in desktop app was asked to save as a file. */
export interface SavedTemplateFile {
  kind: TemplateKind;
  builtIn: boolean;
  name: string;
  label: string;
}

/** Where the stand-in desktop app saves files, as if the person chose this folder. */
export const SAVE_FOLDER = "C:\\Users\\Sam\\Documents";

export interface FakeEngine {
  engine: Engine;
  /** Every command the interface sent, oldest first. */
  dispatched: Command[];
  /** Every question the interface asked, oldest first. */
  queried: Query[];
  /** Every report saved as a file, oldest first. */
  saved: SavedFile[];
  /** Every business document saved as a file, oldest first. */
  savedInvoices: SavedInvoiceFile[];
  /** Every template saved as a file, oldest first. */
  savedTemplates: SavedTemplateFile[];
  /** Every statement or reminder saved as a letter, oldest first. */
  letters: SavedLetter[];
  /** The documents whose originals were opened in another app, by id, oldest first. */
  opened: string[];
  /** Tells the interface the book has changed, as the real engine does. */
  announceChange: () => void;
  /** Says that a document's original has been read, as the reading queue does. */
  announceRead: (hash: string) => void;
  /** The book's copies, their second place, a check of the book, and the text size. */
  backups: FakeBackups;
  /** Where books are and are to go, and those opened lately. */
  places: FakePlaces;
  /** Taking everything out of the book. */
  taking: FakeExport;
  /** New versions of Grev, and the details for a report. */
  updates: FakeUpdates;
  /** The EODHD key saved through the stand-in desktop app, if any. */
  priceKey: () => string | null;
}

/** The folder the stand-in desktop app lets a person choose to watch. */
export const SCANS_FOLDER = "C:\\Users\\Sam\\Scans";

export function fakeEngine(
  options: {
    open?: boolean;
    /** What there is to say of the book's copies, of a check of it, and of a book that did
     * not open. */
    backups?: BackupOptions;
    /** What there is to say of where books are and are to go, and of those opened lately. */
    places?: PlaceOptions;
    /** What there is to say of taking everything out of the book. */
    taking?: ExportOptions;
    /** What there is to say of new versions. */
    updates?: UpdateOptions;
    /** How many dates of automatic schedules are due when the book opens. */
    dueOnOpen?: number;
    /** Whether the book has its budget for 2026. */
    budgets?: boolean;
    /** Whether the chart has a brokerage holding a made-up share, with its trades. */
    investing?: boolean;
    /** Whether the share's register also holds a spin-off typed by hand, not yet marked. */
    typedTrade?: boolean;
    /** Whether prices can be fetched from the internet, as in the desktop app. */
    fetching?: boolean;
    /** Whether the business's details have been given. */
    business?: boolean;
    /** Whether payments have been recorded, and a statement line pays an invoice. */
    payments?: boolean;
    /** Whether the chart has a receivable account, with the bakery's invoice and payment. */
    receivable?: boolean;
    /** Whether two accounts were closed: a savings account, empty, and one for the cinema. */
    closed?: boolean;
    /** What else is said to use an account, by its id. */
    uses?: Record<string, Partial<AccountUsesView>>;
    /** What the bakery takes its documents as; PDF where not said. */
    bakeryTakes?: DocumentFormat;
    /** Whether a supplier's e-invoice also waits for review. */
    einvoiceWaiting?: boolean;
    /** Why no document can be read from now on, where the reading helper cannot be locked in. */
    readingOff?: string;
    /** Whether the bakery has a job, with a cost from Northmill waiting to be charged on, and an
     * issued quote. */
    jobs?: boolean;
    /** Whether the business's records came from GnuCash, with what Grev never makes itself. */
    fromGnucash?: boolean;
    /** Whether the bakery also owes an invoice in euros, past due. */
    lateInEuros?: boolean;
    /** Whether a line in the euro account is also the bakery paying its invoice in euros. */
    lineInEuros?: boolean;
    /** Whether the bakery also has two quotes in euros: one waiting for an answer, and one
     * accepted and not yet invoiced. */
    quotesInEuros?: boolean;
    /** Whether the bakery has also paid 120.00 in euros: 100.00 against its invoice in euros,
     * where it has one, and the rest on account. */
    paymentsInEuros?: boolean;
    /** Whether a line in the euro account pays the bakery back the 20.00 left of that payment,
     * where it has an invoice in euros. */
    lineBackInEuros?: boolean;
    /** Whether the bakery's job also has an invoice in euros, and a cost in euros waiting to be
     * charged on, beside one for no job. */
    jobsInEuros?: boolean;
    /** Whether the bakery also has two drafts in euros: one dated before the price list has a rate
     * for them, and one after. */
    draftsInEuros?: boolean;
    /** Whether the bakery usually pays in euros. */
    paysInEuros?: boolean;
    /** Whether the bakery has a repeating invoice in euros, each one issued at once. */
    repeatsInEuros?: boolean;
    /** The VAT in what an invoice in euros comes to, in percent, as though it were due in
     * dollars; or why the engine gives no figure for it. */
    vat?: number | VatLeftOut;
    /** Whether the supplier's e-invoice waiting for review is in euros. */
    einvoiceInEuros?: boolean;
    /** Whether an invoice gives the bakery 30.00 back, and a bill gives back 20.00 of Northmill's:
     * two documents that came to less than nothing. */
    belowNothing?: boolean;
    /** Whether the business has said where differences are written off. */
    writesOff?: boolean;
    /** With payments, whether the bakery has also been paid 20.00 back, of which 1.50 was a
     * charge. */
    refundCharged?: boolean;
    /** Holds each business document's file until it settles, as a real engine takes a moment
     * to make one. */
    fileWait?: Promise<void>;
    /** How many invoices the bakery was sent before the rest, each paid in full when it fell
     * due: the Sales and Payments lists then run to pages. */
    older?: number;
  } = {},
): FakeEngine {
  let book: BookView | null = options.open === false ? null : BOOK;
  let undo: UndoState = BOOK.undo;
  let transactions = ledger();
  let posted = 0;
  let reconciliations: FakeReconciliation[] = [];
  const owedInEuros: AccountRef = {
    id: "acc-sales-eur",
    path: "sales:EUR",
    kind: "asset",
    commodity: EUR,
  };
  // The chart as it is now: accounts are added to it, renamed, closed and deleted.
  let kept: AccountView[] = [
    ...ACCOUNTS.accounts,
    ...(options.receivable ? [account(RECEIVABLE, "asset", "350.00")] : []),
  ];
  if (options.closed) {
    kept = CLOSED.reduce(withOneMore, kept);
  }
  const inbox = fakeInbox(
    (path) => refIn(kept, path),
    (statement) => reconciliations.some((reconciliation) => reconciliation.statement === statement),
    {
      payment: options.payments === true,
      abroad: options.lineInEuros ? owedInEuros : undefined,
      paidBack: options.lineBackInEuros ? owedInEuros : undefined,
    },
  );
  const repeating = options.repeatsInEuros
    ? repeatingInvoice("doc-repeating", EUR, { ...owedInEuros, id: owedInEuros.path })
    : undefined;
  const schedules = fakeSchedules(refOf, USD, repeating);
  const budgets = fakeBudgets(refOf, USD, options.budgets !== false);
  const documents = fakeDocuments(USD, {
    einvoice: options.einvoiceWaiting === true,
    einvoiceIn: options.einvoiceInEuros ? EUR : undefined,
    readingOff: options.readingOff,
  });
  const invest = fakeInvest(USD, EUR);
  const business = fakeBusiness(USD, {
    setUp: options.business !== false,
    payments: options.payments === true,
    keepPicture: (file, mediaType) => documents.keepPicture(file, mediaType),
    bakeryTakes: options.bakeryTakes,
    jobs: options.jobs === true,
    fromGnucash: options.fromGnucash === true,
    lateIn: options.lateInEuros ? EUR : undefined,
    quotesIn: options.quotesInEuros ? EUR : undefined,
    paymentsIn: options.paymentsInEuros ? EUR : undefined,
    jobsIn: options.jobsInEuros ? EUR : undefined,
    draftsIn: options.draftsInEuros ? EUR : undefined,
    usuallyIn: options.paysInEuros ? EUR : undefined,
    vat: options.vat,
    repeating,
    belowNothing: options.belowNothing,
    writesOff: options.writesOff,
    refundCharged: options.refundCharged,
    older: options.older,
  });
  if (options.receivable) {
    transactions = [
      ...transactions,
      ...receivableLedger(business.contactSummary("contact-bakery")),
    ];
  }
  const investmentReports = fakeInvestmentReports(USD);
  const businessReports = fakeBusinessReports(USD, (id) => business.contactSummary(id));
  const trading = fakeTrades(USD, { typed: options.typedTrade === true });
  const chart = (): AccountsView => ({
    ...ACCOUNTS,
    accounts: [...kept, ...(options.investing ? trading.accounts(USD) : [])],
  });
  const inChart = (id: string): AccountView => {
    const found = chart().accounts.find((candidate) => candidate.id === id);
    if (!found) {
      throw report("account.not_found", `\`${id}\` does not name an account`, { reference: id });
    }
    return found;
  };
  const setHidden = (id: string, hidden: boolean) => {
    kept = kept.map((one) => (one.id === id ? { ...one, hidden, listed: !hidden } : one));
  };
  const usesOf = (id: string): AccountUsesView => {
    const found = inChart(id);
    const through = transactions.filter((transaction) =>
      transaction.splits.some((split) => split.account === id),
    ).length;
    const inside: AccountUseCount[] = kept.some((one) => one.parentId === id)
      ? [{ kind: "accounts", count: kept.filter((one) => one.parentId === id).length }]
      : [];
    const uses: AccountUseCount[] = [
      ...(through > 0 ? [{ kind: "transactions" as const, count: through }] : []),
      ...inside,
    ];
    const holding = found.kind !== "income" && found.kind !== "expense";
    return {
      id,
      path: found.path,
      description: "",
      notes: "",
      uses,
      holds: holding && minor(found.balance) !== 0n ? found.balance : null,
      blocks: inside,
      fixed: uses.length > 0,
      canGroup: through === 0,
      reports: [],
      ...options.uses?.[id],
    };
  };
  const reports = fakeReports(refOf, USD, EUR, () => ({
    waitingLines: inbox.waiting(),
    documentsToReview: documents.waiting(),
    dueSchedules: schedules.dueToAsk(),
    investments: options.investing ? { value: "3802.00", valueBefore: "0.00" } : null,
    investmentAttention: options.investing ? 1 : 0,
    business: business.overview(),
  }));
  let dueOnOpen = options.dueOnOpen ?? 0;
  const dispatched: Command[] = [];
  const queried: Query[] = [];
  const saved: SavedFile[] = [];
  const savedInvoices: SavedInvoiceFile[] = [];
  const savedTemplates: SavedTemplateFile[] = [];
  const letters: SavedLetter[] = [];
  const opened: string[] = [];
  const listeners = new Set<(change: BookChanged) => void>();
  const readers = new Set<(hash: string) => void>();
  let watched: string | null = null;
  const backups = fakeBackups(options.backups ?? {}, {
    session: () => session(),
    open: () => {
      book = BOOK;
    },
  });
  const places = fakePlaces(options.places ?? {}, {
    session: () => session(),
    open: (name = BOOK.name) => {
      book = { ...BOOK, name };
    },
    imported: IMPORTED,
  });
  const taking = fakeExport(options.taking ?? {});
  const updates = fakeUpdates(options.updates ?? {});
  const session = (): Session => ({
    book: book && {
      ...book,
      undo,
      waitingLines: inbox.waiting(),
      dueSchedules: schedules.dueToAsk(),
      dueAutomatic: dueOnOpen,
      documentsToReview: documents.waiting(),
    },
    ...troubleIfAny(),
  });
  // The book that did not open is told of until another one is open.
  const troubleIfAny = (): Pick<Session, "trouble"> => {
    const trouble = book === null ? backups.trouble() : undefined;
    return trouble ? { trouble } : {};
  };
  const done = (result: Outcome["result"]): Outcome => ({
    result,
    changeSet: null,
    touched: ["txn", "split"],
    undo,
  });

  function find(id: string): FakeTransaction {
    const found = transactions.find((transaction) => transaction.id === id);
    if (!found) {
      throw report("transaction.not_found", `there is no transaction ${id}`, { id });
    }
    return found;
  }

  function guardReconciled(transaction: FakeTransaction, confirmed: boolean) {
    const locked = transaction.splits.find((split) => split.state === "reconciled");
    if (locked && !confirmed) {
      throw report(
        "transaction.reconciled",
        `the split in \`${locked.account}\` has been reconciled`,
        { account: locked.account },
      );
    }
  }

  const history = (): HistoryView => ({
    undo,
    entries: [
      {
        changeSet: {
          id: "c2",
          seq: 2,
          kind: "do",
          command: "transaction.post",
          detail: "Weekly shop",
          at: "2026-11-16T10:05:00Z",
        },
        actor: "Sam on DESK",
        changes: 3,
        reverted: false,
      },
      {
        changeSet: {
          id: "c1",
          seq: 1,
          kind: "do",
          command: "book.create",
          detail: "Household",
          at: "2026-11-16T10:00:00Z",
        },
        actor: "Sam on DESK",
        changes: 12,
        reverted: false,
      },
    ],
  });

  const transactionHistory = (id: string): TransactionHistoryView => {
    const transaction = find(id);
    return {
      entries: [
        {
          changeSet: {
            id: `c-${id}`,
            seq: 2,
            kind: "do",
            command: "transaction.post",
            detail: transaction.description,
            at: "2026-11-16T10:05:00Z",
          },
          actor: "Sam on DESK",
          changes: [
            { type: "created" },
            ...transaction.splits.map((split) => ({
              type: "splitAdded" as const,
              account: split.account,
              amount: split.quantity,
              commodity: "USD",
            })),
          ],
        },
      ],
    };
  };

  const announceChange = (kind: BookChanged["changeSet"]["kind"] = "do") => {
    const change: BookChanged = {
      changeSet: {
        id: "change",
        seq: 1,
        kind,
        command: "transaction.post",
        detail: "",
        at: "2026-11-16T10:00:00Z",
      },
      touched: ["txn", "split"],
      undo,
    };
    for (const listener of listeners) {
      listener(change);
    }
  };
  const fetching = invest.fetching;
  const fetchTransport: Partial<Transport> =
    options.fetching === false
      ? {}
      : {
          fetchSettings: fetching.fetchSettings,
          saveFetchSettings: fetching.saveFetchSettings,
          savePriceKey: fetching.savePriceKey,
          forgetPriceKey: fetching.forgetPriceKey,
          fetchPrices: async () => {
            const report = await fetching.fetchPrices();
            // The prices are stored in one change, which every screen hears of.
            if (report.prices + report.rates > 0) {
              announceChange();
            }
            return report;
          },
          searchSymbols: fetching.searchSymbols,
        };

  const transport: Transport = {
    ...fetchTransport,
    ...backups.calls,
    ...places.calls,
    ...taking.calls,
    ...updates.calls,
    watchedFolder: async () => watched,
    watchFolder: async () => {
      watched = SCANS_FOLDER;
      return watched;
    },
    stopWatching: async () => {
      watched = null;
    },
    openOriginal: async (id) => {
      opened.push(id);
    },
    saveReportFile: async (query, name, label) => {
      saved.push({ query, name, label });
      return `${SAVE_FOLDER}\\${name}.${query.format}`;
    },
    saveInvoiceFile: async (id, format, name, label, record) => {
      await options.fileWait;
      // As the desktop app does: an e-invoice is made before the place is asked for, so what it
      // still needs is said first. Then the place is chosen, the copy kept, and every window
      // hears of the change.
      if (format !== "pdf") {
        await transport.query({ type: "invoiceFile", id, format });
      }
      savedInvoices.push({ id, format, name, label, record });
      if (record) {
        await transport.dispatch({ type: "saveInvoiceFile", id, format });
        announceChange();
      }
      return `${SAVE_FOLDER}\\${name}.${format === "xrechnung" ? "xml" : "pdf"}`;
    },
    saveStatementLetter: async (query, label) => {
      letters.push({
        kind: "statement",
        contact: query.contact,
        ...(query.from === undefined ? {} : { from: query.from }),
        ...(query.to === undefined ? {} : { to: query.to }),
        label,
      });
      return `${SAVE_FOLDER}\\Statement.pdf`;
    },
    sendReminder: async (request, label) => {
      // As the desktop app does: the letter is made, the place chosen, the reminder recorded
      // with its copy kept, and every window hears of the change.
      const sent = businessReports.sendReminder(request);
      letters.push({
        kind: "reminder",
        contact: request.contact,
        ...(request.on === undefined ? {} : { to: request.on }),
        label,
      });
      const name = business.contactSummary(request.contact)?.name ?? request.contact;
      undo = { undo: { command: "reminder.send", detail: name, asks: true }, redo: null };
      announceChange();
      return `${SAVE_FOLDER}\\${sent.fileName}`;
    },
    saveTemplateFile: async (kind, builtIn, name, label) => {
      savedTemplates.push({ kind, builtIn, name, label });
      return `${SAVE_FOLDER}\\${name}.typ`;
    },
    session: async () => session(),
    currencies: async () => CURRENCIES,
    charts: async () => CHARTS,
    openBook: async () => {
      book = BOOK;
      return session();
    },
    closeBook: async () => {
      book = null;
      backups.putAway();
      return session();
    },
    dispatch: async (command): Promise<Outcome> => {
      dispatched.push(command);
      switch (command.type) {
        case "undo":
          // Taking back something that went out is asked about first.
          if (undo.undo?.asks) {
            throw report("undo.sent", "it has gone out", { detail: undo.undo.detail });
          }
          undo = { undo: null, redo: SHOP };
          // Every window is told, this one too.
          announceChange("undo");
          return done({ type: "undone", ...SHOP });
        case "undoConfirmed": {
          const undone = undo.undo ?? SHOP;
          if (undone.command === "invoice.mark_sent" || undone.command === "invoice.save_file") {
            business.undoSend();
          }
          if (undone.command === "reminder.send") {
            businessReports.undoSend();
          }
          undo = { undo: SHOP, redo: undone };
          announceChange("undo");
          return done({ type: "undone", ...undone });
        }
        case "redo":
          undo = { undo: SHOP, redo: null };
          announceChange("redo");
          return done({ type: "redone", ...SHOP });
        case "postTransaction": {
          posted += 1;
          const id = `new-${posted}`;
          transactions = [
            ...transactions,
            {
              id,
              date: command.date,
              number: command.number ?? null,
              description: command.description,
              contact: command.contact ? business.contactSummary(command.contact) : null,
              splits: command.splits.map((split, index) => ({
                id: `${id}-${index}`,
                account: split.account,
                quantity: split.quantity,
                memo: split.memo ?? "",
                state: "unreconciled",
              })),
            },
          ];
          return done({ type: "transactionPosted", id });
        }
        case "editTransaction": {
          const transaction = find(command.id);
          guardReconciled(transaction, command.confirmReconciled);
          transactions = transactions.map((candidate) =>
            candidate.id === command.id
              ? {
                  ...candidate,
                  date: command.date,
                  description: command.description,
                  number: command.number || null,
                  // Left out, it stays with whoever it is with; empty, it is with no one.
                  contact:
                    command.contact === undefined
                      ? candidate.contact
                      : command.contact === ""
                        ? null
                        : business.contactSummary(command.contact),
                  splits: command.splits.map((split, index) => ({
                    id: split.id ?? `${command.id}-new-${index}`,
                    account: split.account,
                    quantity: split.quantity,
                    memo: split.memo ?? "",
                    state:
                      candidate.splits.find((old) => old.id === split.id)?.state ?? "unreconciled",
                  })),
                }
              : candidate,
          );
          return done({ type: "transactionEdited", id: command.id });
        }
        case "deleteTransaction": {
          guardReconciled(find(command.id), command.confirmReconciled);
          transactions = transactions.filter((candidate) => candidate.id !== command.id);
          return done({ type: "transactionDeleted", id: command.id });
        }
        case "setCleared": {
          const transaction = find(command.transaction);
          transaction.splits = transaction.splits.map((split) =>
            split.account === command.account
              ? { ...split, state: command.cleared ? "cleared" : "unreconciled" }
              : split,
          );
          return done({ type: "clearedChanged", id: command.transaction });
        }
        case "createAccount": {
          const path = [command.parent ?? [], command.name].flat().join(":");
          if (kept.some((one) => one.path === path)) {
            throw report("account.name_taken", `\`${path}\` is there already`, {
              name: command.name,
            });
          }
          const one = account(path, command.kind ?? "asset", command.opening?.amount ?? "0.00", {
            commodity: command.commodity === EUR.code ? EUR : USD,
            placeholder: command.placeholder,
          });
          kept = withOneMore(kept, one);
          return done({ type: "accountCreated", id: one.id });
        }
        case "editAccount": {
          const { path, name } = inChart(command.account);
          const renamed = `${path.slice(0, path.length - name.length)}${command.name ?? name}`;
          kept = kept.map((one) =>
            one.path === path || one.path.startsWith(`${path}:`)
              ? {
                  ...one,
                  path: `${renamed}${one.path.slice(path.length)}`,
                  name: one.path === path ? (command.name ?? name) : one.name,
                }
              : one,
          );
          return done({ type: "accountEdited", id: command.account });
        }
        case "moveAccount":
          // Said to be done, and no more: where it goes is for the engine's own tests.
          return done({ type: "accountMoved", id: command.account });
        case "closeAccount":
          setHidden(command.account, true);
          return done({ type: "accountClosed", id: command.account });
        case "reopenAccount":
          setHidden(command.account, false);
          return done({ type: "accountReopened", id: command.account });
        case "deleteAccount":
          kept = kept.filter((one) => one.id !== command.account);
          return done({ type: "accountDeleted", id: command.account });
        case "finishReconciliation": {
          const view = reconcileOf(transactions, reconciliations, command.account, undefined);
          const ticked = view.entries.filter((entry) => command.splits.includes(entry.splitId));
          const total = ticked.reduce(
            (sum, entry) => sum + minor(entry.amount),
            minor(view.opening),
          );
          const difference = minor(command.closing) - total;
          if (difference !== 0n && !command.adjustment) {
            throw report("reconcile.not_balanced", "the statement and the ticked differ", {
              difference: canonical(difference, 2),
              commodity: "USD",
            });
          }
          for (const transaction of transactions) {
            for (const split of transaction.splits) {
              if (command.splits.includes(split.id)) {
                split.state = "reconciled";
              }
            }
          }
          const id = `reconciliation-${reconciliations.length + 1}`;
          reconciliations = [
            {
              id,
              account: command.account,
              statementDate: command.statementDate,
              opening: view.opening,
              closing: command.closing,
              splits: [...command.splits],
              statement: command.statement ?? null,
            },
            ...reconciliations,
          ];
          return done({ type: "reconciliationFinished", id });
        }
        case "saveReconciliation": {
          let count = 0;
          for (const transaction of transactions) {
            for (const split of transaction.splits) {
              const wanted = command.cleared.includes(split.id)
                ? "cleared"
                : command.uncleared.includes(split.id)
                  ? "unreconciled"
                  : null;
              if (wanted && split.state !== wanted) {
                split.state = wanted;
                count += 1;
              }
            }
          }
          return done({ type: "reconciliationSaved", count });
        }
        case "reopenReconciliation": {
          const [latest, ...rest] = reconciliations;
          if (!latest || latest.id !== command.id) {
            throw report("reconcile.not_latest", "only the latest can be reopened", {
              latest: latest?.statementDate ?? "",
            });
          }
          for (const transaction of transactions) {
            for (const split of transaction.splits) {
              if (latest.splits.includes(split.id)) {
                split.state = "cleared";
              }
            }
          }
          reconciliations = rest;
          return done({ type: "reconciliationReopened", id: command.id });
        }
        case "enterDueSchedules": {
          const count = dueOnOpen;
          dueOnOpen = 0;
          if (count > 0) {
            undo = {
              undo: { command: "schedule.enter_due", detail: String(count), asks: false },
              redo: null,
            };
          }
          return done({ type: "dueSchedulesEntered", count, invoices: 0, drafts: 0 });
        }
        default: {
          const result =
            inbox.dispatch(command) ??
            schedules.dispatch(command) ??
            budgets.dispatch(command) ??
            documents.dispatch(command) ??
            trading.dispatch(command) ??
            invest.dispatch(command) ??
            business.dispatch(command) ??
            reports.dispatch(command);
          if (!result) {
            throw new Error(`The stand-in engine does not do ${command.type}.`);
          }
          const action = business.takeAction();
          if (action) {
            undo = { undo: action, redo: null };
          }
          return done(result);
        }
      }
    },
    query: async (query: Query): Promise<Answer> => {
      queried.push(query);
      if (book === null) {
        throw new Error("No book is open.");
      }
      switch (query.type) {
        case "book":
          return {
            type: "book",
            ...book,
            undo,
            waitingLines: inbox.waiting(),
            dueSchedules: schedules.dueToAsk(),
            dueAutomatic: dueOnOpen,
            documentsToReview: documents.waiting(),
          };
        case "accounts":
          return { type: "accounts", ...chart() };
        case "accountUses":
          return { type: "accountUses", ...usesOf(query.account) };
        case "dayRate":
          return { type: "dayRate", rate: query.currency === EUR.code ? "1.08" : null };
        case "history":
          return { type: "history", ...history() };
        case "verify":
          return { type: "verify", healthy: true, problems: [] };
        case "register": {
          const traded = trading.register(query);
          if (traded) {
            return { type: "register", ...traded };
          }
          const view = registerOf(transactions, query, chart().accounts);
          return {
            type: "register",
            ...view,
            rows: view.rows.map((row) => ({
              ...row,
              documents: documents.countFor(row.transactionId),
            })),
            waiting: inbox.waiting(query.account),
          };
        }
        case "transaction": {
          const typed = trading.transaction(query.id);
          if (typed) {
            return { type: "transaction", ...typed };
          }
          return {
            type: "transaction",
            ...viewOf(find(query.id)),
            documents: documents.ofTransaction(query.id),
          };
        }
        case "suggest": {
          const typed = query.text.toLowerCase();
          const latest = new Map<string, FakeTransaction>();
          for (const transaction of transactions) {
            if (transaction.description.toLowerCase().startsWith(typed)) {
              latest.set(transaction.description, transaction);
            }
          }
          return { type: "suggest", transactions: [...latest.values()].map(viewOf) };
        }
        case "transactionHistory":
          if (trading.transaction(query.id)) {
            return { type: "transactionHistory", entries: [] };
          }
          return { type: "transactionHistory", ...transactionHistory(query.id) };
        case "reconcile": {
          const view = reconcileOf(transactions, reconciliations, query.account, query.statement);
          const offered =
            query.account === "Assets:Checking" &&
            !reconciliations.some((reconciliation) => reconciliation.statement === "s1")
              ? inbox.toReconcile()
              : null;
          return { type: "reconcile", ...view, statement: offered };
        }
        case "paymentDraft": {
          // A payment that is a statement line takes the line's date, amount and account.
          const line =
            query.line === undefined ? null : inbox.query({ type: "inboxLine", id: query.line });
          const asked =
            line?.type === "inboxLine"
              ? {
                  ...query,
                  date: line.row.date,
                  amount: line.row.amount.replace("-", ""),
                  account: line.row.account.id,
                }
              : query;
          const answer = business.query(asked);
          if (!answer) {
            throw new Error("The stand-in engine does not answer paymentDraft.");
          }
          return answer;
        }
        default: {
          const answer =
            inbox.query(query) ??
            schedules.query(query) ??
            budgets.query(query) ??
            documents.query(query) ??
            trading.query(query) ??
            invest.query(query) ??
            investmentReports.query(query) ??
            businessReports.query(query) ??
            business.query(query) ??
            reports.query(query);
          if (!answer) {
            throw new Error(`The stand-in engine does not answer ${query.type}.`);
          }
          return answer;
        }
      }
    },
    onChanged: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    onRead: (listener) => {
      readers.add(listener);
      return () => readers.delete(listener);
    },
  };

  return {
    engine: new Engine(transport),
    dispatched,
    queried,
    saved,
    savedInvoices,
    savedTemplates,
    letters,
    opened,
    announceChange,
    backups,
    places,
    taking,
    updates,
    priceKey: fetching.key,
    announceRead: (hash) => {
      for (const listener of readers) {
        listener(hash);
      }
    },
  };
}
