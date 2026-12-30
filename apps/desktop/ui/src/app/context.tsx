// What every screen can reach: the engine, the names of its cached answers, and a place
// to report a failure.

import { createContext, type ReactNode, useCallback, useContext, useMemo, useState } from "react";
import { Icon } from "../components/Icon";
import type { Engine } from "../engine";
import { describeError, useT } from "../i18n";

const EngineContext = createContext<Engine | null>(null);

export function EngineProvider({ engine, children }: { engine: Engine; children: ReactNode }) {
  return <EngineContext.Provider value={engine}>{children}</EngineContext.Provider>;
}

export function useEngine(): Engine {
  const engine = useContext(EngineContext);
  if (!engine) {
    throw new Error("useEngine was called outside an EngineProvider.");
  }
  return engine;
}

/**
 * The names under which answers from the engine are cached. Everything that depends on
 * the open book's contents sits under `book`, so one instruction refreshes all of it
 * after a change.
 */
export const keys = {
  session: ["session"],
  currencies: ["currencies"],
  /** The sets of accounts a new book can begin with. */
  charts: ["charts"],
  book: ["book"],
  bookInfo: ["book", "info"],
  accounts: ["book", "accounts"],
  /** What uses one account. */
  accountUses: (id: string) => ["book", "accountUses", id] as const,
  /** What a currency was worth on a day, in the book's own. */
  dayRate: (currency: string, date: string) => ["book", "dayRate", currency, date] as const,
  history: ["book", "history"],
  /**
   * One account's register, under one filter: alone, or with the accounts below it, and only
   * the transactions that also touch some others, where asked.
   */
  register: (
    account: string,
    filter: string,
    subaccounts = false,
    withAccounts = "",
    currency = "",
    on = "",
  ) => ["book", "register", account, filter, subaccounts, withAccounts, currency, on] as const,
  transaction: (id: string) => ["book", "transaction", id] as const,
  transactionHistory: (id: string) => ["book", "transactionHistory", id] as const,
  suggest: (account: string, text: string) => ["book", "suggest", account, text] as const,
  /** Everything about the inbox, so one instruction refreshes all of it. */
  inbox: ["book", "inbox"],
  /** One window of the inbox, for one account or all, one choice of lines, one filter. */
  inboxRows: (account: string, show: string, filter: string) =>
    ["book", "inbox", "rows", account, show, filter] as const,
  inboxLine: (id: string) => ["book", "inbox", "line", id] as const,
  statements: ["book", "statements"],
  rules: ["book", "rules"],
  testRule: (condition: string, from: string) => ["book", "testRule", condition, from] as const,
  /** Reconciling one account, against one statement or the one proposed. */
  reconcile: (account: string, statement: string) =>
    ["book", "reconcile", account, statement] as const,
  /** Every schedule, with what is due on a day. */
  schedules: (today: string) => ["book", "schedules", today] as const,
  /** The first dates a way of repeating gives. */
  scheduleDates: (pattern: string) => ["scheduleDates", pattern] as const,
  budgets: ["book", "budgets"],
  /** The business's details, and what it has set up. */
  business: ["book", "business"],
  /** Contacts of one role or all, holding some words, active or all. */
  contacts: (role: string, search: string, inactive: boolean) =>
    ["book", "contacts", role, search, inactive] as const,
  /** One contact, with everything it names. */
  contact: (id: string) => ["book", "contact", id] as const,
  /** Every way of saying when payment is due. */
  terms: ["book", "terms"],
  /** Every tax code and rate, with what each is on a day. */
  taxCodes: (on: string) => ["book", "taxCodes", on] as const,
  /** The tax packs Grev comes with. */
  taxPacks: ["book", "taxPacks"],
  /** Every series numbers are given from. */
  series: ["book", "series"],
  /** The book's own template of a kind, if it keeps one, and the one Grev comes with. */
  template: (kind: string) => ["book", "template", kind] as const,
  /** The business's logo, as the picture kept. */
  logo: (id: string) => ["book", "documents", "logo", id] as const,
  /** The documents of one side, of a kind and a state, holding some words. */
  invoices: (side: string, kind: string, state: string, search: string) =>
    ["book", "invoices", side, kind, state, search] as const,
  /** One business document, whole. */
  invoice: (id: string) => ["book", "invoice", id] as const,
  /** What issuing or entering a draft would do. */
  invoicePreview: (id: string, rate: string) => ["book", "invoicePreview", id, rate] as const,
  /** What is open: everyone's or one contact's, on one side or both. */
  openItems: (contact: string, side: string) => ["book", "openItems", contact, side] as const,
  /** What a payment would settle, as the drawer proposes it for what has been typed. */
  paymentDraft: (request: string) => ["book", "paymentDraft", request] as const,
  /** A contact's page: what is open with them, their documents and their payments. */
  contactPage: (id: string) => ["book", "contactPage", id] as const,
  /** Jobs: one contact's or everyone's, closed ones too or not, holding some words. */
  jobs: (contact: string, closed: boolean, search: string) =>
    ["book", "jobs", contact, closed, search] as const,
  /** One job's page. */
  job: (id: string) => ["book", "job", id] as const,
  /** Costs waiting to be charged on: one customer's, in one currency. */
  costs: (contact: string, currency: string) => ["book", "costs", contact, currency] as const,
  /** Payments of one side or both, one contact's or everyone's, holding some words, every one or
   * only those with money left over. */
  payments: (side: string, contact: string, search: string, unallocated: boolean) =>
    ["book", "payments", side, contact, search, unallocated] as const,
  /** Every security, with what holds it and its latest price. */
  securities: ["book", "securities"],
  /** Every security and currency besides the book's own, with its latest price. */
  priceList: ["book", "priceList"],
  /** How prices are fetched from the internet for the book, on this computer. */
  fetchSettings: ["book", "fetchSettings"],
  /** What fetching prices would ask for, and of whom. */
  fetchPlan: ["book", "fetchPlan"],
  /** One security's or currency's prices, in one currency or all. */
  priceHistory: (commodity: string, currency: string) =>
    ["book", "priceHistory", commodity, currency] as const,
  /** What every account holding a security holds. */
  holdings: ["book", "holdings"],
  /** How cost is worked out, and what the accounts are for. */
  investmentSettings: ["book", "investmentSettings"],
  /** The Investments screen on a day, with holdings sold or not. */
  investments: (asOf: string, sold: boolean) => ["book", "investments", asOf, sold] as const,
  /** One of the investment reports, as asked for. */
  investmentReport: (query: string) => ["book", "investmentReport", query] as const,
  /** One of the business reports, as asked for. */
  businessReport: (query: string) => ["book", "businessReport", query] as const,
  /** Each customer with something past due on a day, and the reminders sent. */
  reminders: (on: string) => ["book", "reminders", on] as const,
  /** One security's page on a day. */
  securityPage: (security: string, asOf: string) =>
    ["book", "securityPage", security, asOf] as const,
  /** A trade as it would be, worked out from what is typed. */
  tradePreview: (trade: string) => ["book", "tradePreview", trade] as const,
  /** A trade as it was entered, to change it. */
  tradeDraft: (id: string) => ["book", "tradeDraft", id] as const,
  /** Every report there is, and the financial year. */
  reports: ["book", "reports"],
  /** One report, as asked for. */
  report: (query: string) => ["book", "report", query] as const,
  /** Entries grouped and added up, as asked for. */
  explore: (query: string) => ["book", "explore", query] as const,
  /** One reconciliation of an account, set out. */
  reconciliationReport: (account: string, reconciliation: string) =>
    ["book", "reconciliationReport", account, reconciliation] as const,
  /** A report kept by name, and what it shows. */
  savedReport: (id: string) => ["book", "savedReport", id] as const,
  /** The book at a glance, as of a day. */
  overview: (today: string) => ["book", "overview", today] as const,
  /** One budget against what happened: a period, or the year it falls in, as of a day. */
  budget: (id: string, period: number, span: string, today: string) =>
    ["book", "budget", id, period, span, today] as const,
  /** Everything about documents, so one instruction refreshes all of it. */
  documents: ["book", "documents"],
  /**
   * One window of documents: which stand where, of which kind, under one filter, and for
   * those waiting, where they stand in review.
   */
  documentRows: (state: string, kind: string, filter: string, review = "") =>
    ["book", "documents", "rows", state, kind, filter, review] as const,
  document: (id: string) => ["book", "documents", "one", id] as const,
  documentHistory: (id: string) => ["book", "documents", "history", id] as const,
  /** What a document waiting to be reviewed says, and what to do with it. */
  documentReview: (id: string) => ["book", "documents", "review", id] as const,
  /** One page of a document as reading drew it. */
  documentPage: (id: string, page: number) => ["book", "documents", "page", id, page] as const,
  /**
   * A document's thumbnail, by how far reading it has got: it changes only when that does, so
   * it is kept apart from the book's answers, which every change refreshes.
   */
  documentThumbnail: (id: string, reading: string) => ["documentThumbnail", id, reading] as const,
  /** How long documents are kept, and those past their period. */
  keeping: ["book", "documents", "keeping"],
  /** The room documents take: slower to answer, so asked for apart. */
  documentSpace: ["book", "documents", "space"],
  /** The files in the documents folder that no document holds. */
  looseOriginals: ["book", "documents", "loose"],
  /** The folder watched for new documents: a setting of this computer, not of the book. */
  watchedFolder: ["watchedFolder"],
  /** What the list of accounts says as it opens, left by the register of one just deleted. */
  accountDeleted: ["book", "accountDeleted"],
  /** The report of the latest import, shown once the imported book opens. */
  importReport: ["importReport"],
  /** The open book's copies, and the second place they go to. */
  backups: ["book", "backups"],
  /** Where the open book is, and how much room it takes. */
  bookPlace: ["book", "place"],
  /** Whether the book is in a good place. */
  whereabouts: ["book", "whereabouts"],
  /** The folder suggested for a new book, or for the open one to be moved to. */
  booksPlace: (moving: boolean) => ["booksPlace", moving] as const,
  /** The books opened on this computer lately. */
  recentBooks: ["recentBooks"],
  /** What the latest check of the open book found. Asked for only by hand. */
  check: ["book", "check"],
  /** What came of taking everything out of the open book the last time. */
  takenOut: ["book", "takenOut"],
  /** What came of taking a book back to a copy, or of bringing one back, told once it is open. */
  returned: ["returned"],
  /** How the interface looks on this computer. */
  interface: ["interface"],
  /** What is known of new versions of Grev, and whether it may look for them. */
  updates: ["updates"],
  /** The licences of what others made that Grev is built on. */
  notices: ["notices"],
} as const;

interface Problems {
  current: unknown;
  /** Shows a failure to the reader. A later one replaces it. */
  report: (error: unknown) => void;
  dismiss: () => void;
}

const ProblemsContext = createContext<Problems | null>(null);

export function ProblemsProvider({ children }: { children: ReactNode }) {
  const [current, setCurrent] = useState<unknown>(null);
  const report = useCallback((error: unknown) => setCurrent(error), []);
  const dismiss = useCallback(() => setCurrent(null), []);
  const value = useMemo(() => ({ current, report, dismiss }), [current, report, dismiss]);
  return <ProblemsContext.Provider value={value}>{children}</ProblemsContext.Provider>;
}

export function useProblems(): Problems {
  const problems = useContext(ProblemsContext);
  if (!problems) {
    throw new Error("useProblems was called outside a ProblemsProvider.");
  }
  return problems;
}

/** The latest failure, in words, with a way to put it away. Nothing when there is none. */
export function ProblemBanner() {
  const { current, dismiss } = useProblems();
  const t = useT();
  if (current === null) {
    return null;
  }
  return (
    <div className="banner banner-negative problem" role="alert">
      <Icon name="error" />
      <span className="problem-text">{describeError(t, current)}</span>
      <button type="button" className="btn btn-sm" onClick={dismiss}>
        {t("error.dismiss")}
      </button>
    </div>
  );
}
