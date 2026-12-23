// The stand-in engine's reports: the statements to list, the financial year, answers for an
// income statement, a balance sheet, a trial balance, a cash flow, sales tax and tax lines, the
// Overview, the Explorer over what was spent, reports saved by name, and two reconciliations
// of Checking.
//
// The flows follow the stand-in's own ledger: 54.20 of groceries on 14 November 2026 and 80.00
// dining out the day after, both paid from Checking. Balances are fixed. The day the reports are
// asked on is fixed too, so the tests do not depend on the clock.

import type {
  AccountRef,
  Answer,
  Command,
  CommodityView,
  ErrorReport,
  ExploreKey,
  ExploreLine,
  ExploreQuery,
  ExploreView,
  Outcome,
  OverviewBusiness,
  OverviewMonth,
  OverviewView,
  Query,
  ReconciliationReport,
  ReconciliationReportQuery,
  ReconciliationReportView,
  ReportColumn,
  ReportQuery,
  ReportRow,
  ReportView,
  SavedDefinition,
  SavedReportView,
} from "../engine";

/** The day the stand-in's reports count from. */
export const REPORT_DAY = "2026-11-21";

/** What waits for the reader, as the stand-in's session counts it. */
export interface Waiting {
  waitingLines: number;
  documentsToReview: number;
  dueSchedules: number;
  /** What the holdings are worth, where the book holds securities. */
  investments?: { value: string; valueBefore: string } | null;
  /** How many things on the Investments screen need attention. */
  investmentAttention?: number;
  /** What is owed each way, and what waits to be done, where the book has a business. */
  business?: {
    figures: OverviewBusiness;
    overdueInvoices: number;
    billsDue: number;
    salesDrafts: number;
    purchaseDrafts: number;
    unallocatedPayments: number;
  } | null;
}

export interface FakeReports {
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
}

/**
 * What was spent, by account, with the transaction's words and whom it was with, as the ledger
 * holds it.
 */
const SPENT: {
  account: string;
  date: string;
  description: string;
  cents: number;
  contact: { id: string; name: string } | null;
}[] = [
  {
    account: "Expenses:Groceries",
    date: "2026-11-14",
    description: "Weekly shop",
    cents: 5420,
    contact: { id: "contact-bakery", name: "Harbor Lane Bakery (made up)" },
  },
  {
    account: "Expenses:Dining out",
    date: "2026-11-15",
    description: "Dinner",
    cents: 8000,
    contact: null,
  },
];

const decimal = (cents: number): string => (cents / 100).toFixed(2);

function failure(code: string, details: Record<string, string> = {}): ErrorReport {
  return { code, message: code, details };
}

/** The dates a query asks for, counted from the stand-in's day. */
function datesOf(query: ReportQuery, balance: boolean): { from: string; to: string } {
  const year = Number(REPORT_DAY.slice(0, 4));
  if (query.from !== undefined || query.to !== undefined) {
    const to = query.to ?? REPORT_DAY;
    return { from: query.from ?? to, to };
  }
  switch (query.preset ?? (balance ? "today" : "this_year")) {
    case "today":
      return { from: REPORT_DAY, to: REPORT_DAY };
    case "last_year":
      return { from: `${year - 1}-01-01`, to: `${year - 1}-12-31` };
    default:
      return { from: `${year}-01-01`, to: `${year}-12-31` };
  }
}

/** The last day of the month a day is in. */
function monthEnd(day: string): string {
  const [year = 2000, month = 1] = day.split("-").map(Number);
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return `${day.slice(0, 7)}-${String(last).padStart(2, "0")}`;
}

/** Every month a run of dates covers, by its first day. */
function monthsOf(from: string, to: string): string[] {
  const months: string[] = [];
  let [year = 2000, month = 1] = from.split("-").map(Number);
  while (`${year}-${String(month).padStart(2, "0")}-01` <= to) {
    months.push(`${year}-${String(month).padStart(2, "0")}-01`);
    month += 1;
    if (month > 12) {
      month = 1;
      year += 1;
    }
  }
  return months;
}

/**
 * The stand-in's exploration of what was spent: by account at any level, by description, by
 * contact or by month, with months as columns or none.
 */
function exploreOf(
  query: ExploreQuery,
  refOf: (path: string) => AccountRef,
  currency: CommodityView,
): ExploreView {
  const { from, to } = datesOf(
    {
      report: "explore",
      by: "one",
      compare: "nothing",
      zero: false,
      filter: "",
      cash: [],
      sales: [],
      purchases: [],
      tax: [],
      lines: [],
      ...(query.preset ? { preset: query.preset } : {}),
      ...(query.from ? { from: query.from } : {}),
      ...(query.to ? { to: query.to } : {}),
    },
    false,
  );
  const roots = query.accounts.map((account) => refOf(account));
  const inScope = (path: string) =>
    roots.length === 0 ||
    roots.some((root) => path === root.path || path.startsWith(`${root.path}:`));
  const entries = SPENT.filter(
    (entry) => entry.date >= from && entry.date <= to && inScope(entry.account),
  ).filter((entry) => {
    const words = query.filter.trim().toLowerCase();
    return words === "" || entry.description.toLowerCase().includes(words);
  });
  const keyOf = (dimension: string, entry: (typeof SPENT)[number]): ExploreKey => {
    switch (dimension) {
      case "description":
        return {
          value: { type: "description", text: entry.description },
          terms: `description:"${entry.description}"`,
          with: [],
          register: null,
          opens: true,
        };
      case "month": {
        const first = `${entry.date.slice(0, 7)}-01`;
        return periodKey(first);
      }
      case "contact":
        return entry.contact
          ? {
              value: { type: "contact", ...entry.contact },
              terms: `contact:"${entry.contact.name}"`,
              with: [],
              register: null,
              opens: true,
            }
          : { value: { type: "noContact" }, terms: "", with: [], register: null, opens: false };
      default: {
        const path = dimension === "account:1" ? "Expenses" : entry.account;
        const subaccounts = dimension !== "account";
        return {
          value: { type: "account", account: refOf(path), subaccounts },
          terms: "",
          with: [],
          register: { account: path, subaccounts, with: [] },
          opens: true,
        };
      }
    }
  };
  const periodKey = (first: string): ExploreKey => ({
    value: { type: "period", from: first, to: monthEnd(first) },
    terms: `from:${first} to:${monthEnd(first)}`,
    with: [],
    register: null,
    opens: true,
  });
  const columns = query.columns ?? null;
  const heads = columns === "month" ? monthsOf(from, to).map(periodKey) : [];
  const figure = (found: typeof entries): string | null => {
    if (found.length === 0) {
      return null;
    }
    if (query.measure === "transactions") {
      return String(found.length);
    }
    if (query.measure === "money_out") {
      return null;
    }
    return decimal(found.reduce((all, entry) => all + entry.cents, 0));
  };
  const name = (key: ExploreKey) => JSON.stringify(key.value);
  const groups = new Map<string, { keys: ExploreKey[]; entries: typeof entries }>();
  for (const entry of entries) {
    const keys = query.rows.map((dimension) => keyOf(dimension, entry));
    const id = keys.map(name).join("|");
    const group = groups.get(id) ?? { keys, entries: [] };
    group.entries.push(entry);
    groups.set(id, group);
  }
  const lines: ExploreLine[] = [...groups.values()].map((group) => ({
    keys: group.keys,
    figures: [
      ...heads.map((head) =>
        figure(group.entries.filter((entry) => name(keyOf("month", entry)) === name(head))),
      ),
      figure(group.entries),
    ],
  }));
  const [root] = roots;
  return {
    from,
    to,
    today: REPORT_DAY,
    yearStart: "01-01",
    rows: query.rows,
    columns,
    measure: query.measure,
    accounts: roots,
    currency,
    own: query.own,
    currencies: [currency],
    filter: query.filter.trim(),
    terms: `from:${from} to:${to}`,
    measureTerms:
      query.measure === "money_in" ? "money:in" : query.measure === "money_out" ? "money:out" : "",
    register: roots.length === 1 && root ? { account: root.id, subaccounts: true, with: [] } : null,
    heads,
    lines,
    totals: [
      ...heads.map((head) =>
        figure(entries.filter((entry) => name(keyOf("month", entry)) === name(head))),
      ),
      figure(entries),
    ],
    notes: {
      entries: entries.length,
      leftOut: [],
      converted: [],
      closingLeftOut: 0,
      ignored: [],
      rowsTogether: 0,
      columnsTogether: 0,
    },
  };
}

export function fakeReports(
  refOf: (path: string) => AccountRef,
  currency: CommodityView,
  euro: CommodityView,
  waiting: () => Waiting = () => ({ waitingLines: 0, documentsToReview: 0, dueSchedules: 0 }),
): FakeReports {
  let yearStart = "01-01";
  let saved: SavedReportView[] = [];
  let savedCount = 0;

  /** A definition as it is kept: without the day it was saved on. */
  const kept = (definition: SavedDefinition): SavedDefinition => {
    const { today: _today, ...rest } = definition;
    return rest as SavedDefinition;
  };
  const nameOf = (name: string, except?: string): string => {
    const trimmed = name.trim();
    if (trimmed === "") {
      throw failure("report.name_required");
    }
    if (
      saved.some(
        (report) => report.id !== except && report.name.toLowerCase() === trimmed.toLowerCase(),
      )
    ) {
      throw failure("report.name_taken", { name: trimmed });
    }
    return trimmed;
  };
  const savedOf = (id: string): SavedReportView => {
    const found = saved.find((report) => report.id === id);
    if (!found) {
      throw failure("report.not_found", { report: id });
    }
    return found;
  };

  const accountRow = (
    key: string,
    path: string,
    depth: number,
    figures: (string | null)[],
    extra: Partial<ReportRow> = {},
  ): ReportRow => ({
    kind: "account",
    key,
    account: path.endsWith("Opening balances")
      ? { id: path, path, kind: "equity", commodity: currency }
      : refOf(path),
    depth,
    hasChildren: false,
    figures,
    drill: { type: "register", account: path, subaccounts: false, with: [] },
    leftOut: 0,
    converted: false,
    ...extra,
  });
  const totalRow = (key: string, figure: string, kind: ReportRow["kind"] = "total"): ReportRow => ({
    kind,
    key,
    account: null,
    depth: 0,
    hasChildren: false,
    figures: [figure],
    drill: null,
    leftOut: 0,
    converted: false,
  });
  const section = (key: string): ReportRow => ({
    ...totalRow(key, ""),
    kind: "section",
    figures: [],
  });

  function view(
    query: ReportQuery,
    shape: Pick<ReportView, "measure" | "layout" | "columns" | "rows" | "tiles"> &
      Partial<ReportView>,
  ): ReportView {
    return {
      report: query.report,
      from: shape.measure === "balance" ? null : (shape.columns[0]?.from ?? null),
      to: shape.columns[0]?.to ?? REPORT_DAY,
      today: REPORT_DAY,
      yearStart,
      currency,
      currencies: [currency],
      notes: {
        leftOut: [],
        converted: [],
        closingLeftOut: false,
        ignored: [],
        cashLinesLeftOut: false,
      },
      filter: query.filter,
      cash: [],
      budget: null,
      budgets: [],
      taxAccounts: null,
      taxLines: [],
      ...shape,
    };
  }

  /**
   * Sales tax over the dates: the stand-in finds no tax accounts of its own, so it counts what
   * it is asked to, 10 per cent of each purchase account's spending as the tax paid on it.
   */
  function salesTax(query: ReportQuery): ReportView {
    const { from, to } = datesOf(query, false);
    const column: ReportColumn = {
      kind: "period",
      from,
      to,
      terms: `from:${from} to:${to}`,
      period: null,
    };
    const spent = spending(from, to, query.filter);
    const purchases = query.purchases.map(refOf);
    const tax = query.tax.map(refOf);
    const bought = purchases.reduce((sum, account) => sum + (spent.get(account.path) ?? 0), 0);
    const paid = tax.length > 0 ? Math.round(bought / 10) : 0;
    const rows: ReportRow[] = [
      section("sales"),
      totalRow("sales", "0.00"),
      section("tax-on-sales"),
      totalRow("tax-on-sales", "0.00"),
      section("purchases"),
      ...purchases.map((account) =>
        accountRow("purchases", account.path, 0, [decimal(spent.get(account.path) ?? 0)]),
      ),
      totalRow("purchases", decimal(bought)),
      section("tax-on-purchases"),
      ...tax.map((account) =>
        accountRow("tax-on-purchases", account.path, 0, [decimal(paid)], {
          drill: {
            type: "register",
            account: account.path,
            subaccounts: false,
            with: purchases.map((purchase) => purchase.id),
          },
        }),
      ),
      totalRow("tax-on-purchases", decimal(paid)),
      totalRow("tax-due", decimal(-paid)),
    ];
    return view(query, {
      measure: "flow",
      layout: "tree",
      columns: [column],
      rows,
      tiles: [
        { key: "sales", figure: "0.00" },
        { key: "tax-on-sales", figure: "0.00" },
        { key: "tax-on-purchases", figure: decimal(paid) },
        { key: "tax-due", figure: decimal(-paid) },
      ],
      taxAccounts: {
        sales: query.sales.map(refOf),
        purchases,
        tax,
        found: query.sales.length + query.purchases.length + query.tax.length === 0,
      },
    });
  }

  /** Tax lines over the dates: each line what was spent in the accounts chosen for it. */
  function taxLines(query: ReportQuery): ReportView {
    const { from, to } = datesOf(query, false);
    const column: ReportColumn = {
      kind: "period",
      from,
      to,
      terms: `from:${from} to:${to}`,
      period: null,
    };
    const spent = spending(from, to, query.filter);
    const rows: ReportRow[] = [];
    for (const line of query.lines) {
      if (line.name.trim() === "") {
        throw failure("report.line_name_required");
      }
      const accounts = line.accounts.map(refOf);
      const under = (path: string) =>
        [...spent.entries()]
          .filter(([spentIn]) => spentIn === path || spentIn.startsWith(`${path}:`))
          .reduce((sum, [, cents]) => sum + cents, 0);
      const total = accounts.reduce((sum, account) => sum + under(account.path), 0);
      rows.push({
        ...totalRow(line.name.trim(), decimal(total), "line"),
        hasChildren: accounts.length > 0,
      });
      for (const account of accounts) {
        rows.push(
          accountRow(line.name.trim(), account.path, 1, [decimal(under(account.path))], {
            drill: {
              type: "register",
              account: account.path,
              subaccounts: account.path === "Expenses",
              with: [],
            },
          }),
        );
      }
    }
    return view(query, {
      measure: "flow",
      layout: "lines",
      columns: [column],
      rows,
      tiles: [],
      taxLines: query.lines.map((line) => ({
        name: line.name.trim(),
        accounts: line.accounts.map(refOf),
      })),
    });
  }

  /**
   * Checking reconciled twice: to 30 September, from nothing to the 1,000.00 opening balance;
   * and to 31 October, the pay in and the rent out, with a shop and a refund at the month's end
   * still on their way.
   */
  function reconciliationReport(query: ReconciliationReportQuery): ReconciliationReportView {
    const checking = refOf("Assets:Checking");
    const line = (
      date: string,
      description: string,
      amount: string,
      reconciledOn: string | null = null,
    ) => ({
      transactionId: `${date}-${description}`,
      date,
      number: null,
      description,
      memo: "",
      amount,
      reconciledOn,
    });
    const october: ReconciliationReport = {
      id: "rec-october",
      statementDate: "2026-10-31",
      opening: "1000.00",
      closing: "2300.00",
      added: "2500.00",
      takenOff: "-1200.00",
      covered: [line("2026-10-01", "Pay", "2500.00"), line("2026-10-03", "Rent", "-1200.00")],
      outstanding: [
        line("2026-10-30", "Corner shop", "-54.20"),
        line("2026-10-31", "Refund", "20.00"),
      ],
      outstandingAdded: "20.00",
      outstandingTakenOff: "-54.20",
      bookedLater: "0.00",
      bookBalance: "2265.80",
      difference: "0.00",
      changed: false,
      // The evening of the 2nd in New York, where the tests are.
      finishedAt: "2026-11-03T01:30:00Z",
      finishedBy: "owner",
      statementFile: "october.ofx",
      document: null,
    };
    const september: ReconciliationReport = {
      ...october,
      id: "rec-september",
      statementDate: "2026-09-30",
      opening: "0.00",
      closing: "1000.00",
      added: "1000.00",
      takenOff: "0.00",
      covered: [line("2026-09-01", "Opening", "1000.00")],
      outstanding: [],
      outstandingAdded: "0.00",
      outstandingTakenOff: "0.00",
      bookBalance: "1000.00",
      statementFile: null,
    };
    if (query.account !== undefined && query.account !== checking.id) {
      return {
        accounts: [checking],
        account: refOf(query.account),
        reconciliations: [],
        report: null,
      };
    }
    const report = query.reconciliation === september.id ? september : october;
    if (query.reconciliation !== undefined && query.reconciliation !== report.id) {
      throw failure("reconcile.not_found", { id: query.reconciliation });
    }
    return {
      accounts: [checking],
      account: checking,
      reconciliations: [october, september].map((one) => ({
        id: one.id,
        statementDate: one.statementDate,
        closing: one.closing,
        changed: one.changed,
      })),
      report,
    };
  }

  /** What was spent in each account over the dates, of what the filter's words keep. */
  function spending(from: string, to: string, filter: string) {
    const words = filter
      .toLowerCase()
      .split(/\s+/)
      .filter((word) => word !== "" && !word.includes(":"));
    const spent = new Map<string, number>();
    for (const entry of SPENT) {
      const kept = words.every((word) => entry.description.toLowerCase().includes(word));
      if (entry.date >= from && entry.date <= to && kept) {
        spent.set(entry.account, (spent.get(entry.account) ?? 0) + entry.cents);
      }
    }
    return spent;
  }

  function incomeStatement(query: ReportQuery): ReportView {
    const { from, to } = datesOf(query, false);
    const column: ReportColumn = {
      kind: "period",
      from,
      to,
      terms: `from:${from} to:${to}`,
      period: null,
    };
    const spent = spending(from, to, query.filter);
    const total = [...spent.values()].reduce((sum, cents) => sum + cents, 0);
    const rows: ReportRow[] = [section("income"), totalRow("income", "0.00"), section("expenses")];
    if (total !== 0) {
      rows.push(
        accountRow("expenses", "Expenses", 0, [decimal(total)], {
          hasChildren: true,
          drill: { type: "register", account: "Expenses", subaccounts: true, with: [] },
        }),
      );
      for (const path of ["Expenses:Groceries", "Expenses:Dining out"]) {
        const cents = spent.get(path) ?? 0;
        if (cents !== 0 || query.zero) {
          rows.push(accountRow("expenses", path, 1, [decimal(cents)]));
        }
      }
    }
    rows.push(totalRow("expenses", decimal(total)), totalRow("net-income", decimal(-total)));
    return view(query, {
      measure: "flow",
      layout: "tree",
      columns: [column],
      rows,
      tiles: [
        { key: "income", figure: "0.00" },
        { key: "expenses", figure: decimal(total) },
        { key: "net-income", figure: decimal(-total) },
      ],
    });
  }

  function balanceColumn(query: ReportQuery): ReportColumn {
    const { to } = datesOf(query, true);
    return { kind: "period", from: to, to, terms: `to:${to}`, period: null };
  }

  function balanceSheet(query: ReportQuery): ReportView {
    const column = balanceColumn(query);
    if (query.currency) {
      return convertedBalanceSheet(query, column);
    }
    return view(query, {
      measure: "balance",
      layout: "tree",
      columns: [column],
      rows: [
        section("assets"),
        accountRow("assets", "Assets", 0, ["1450.00"], {
          hasChildren: true,
          leftOut: 1,
          drill: { type: "register", account: "Assets", subaccounts: true, with: [] },
        }),
        accountRow("assets", "Assets:Checking", 1, ["1500.00"]),
        accountRow("assets", "Assets:Cash", 1, ["-50.00"]),
        accountRow("assets", "Assets:Euro account", 1, ["100.00"]),
        totalRow("assets", "1450.00"),
        section("liabilities"),
        accountRow("liabilities", "Liabilities", 0, ["80.00"], {
          hasChildren: true,
          drill: { type: "register", account: "Liabilities", subaccounts: true, with: [] },
        }),
        accountRow("liabilities", "Liabilities:Credit card", 1, ["80.00"]),
        totalRow("liabilities", "80.00"),
        section("equity"),
        {
          ...totalRow("earnings", "1370.00", "line"),
          drill: { type: "report", report: "income-statement", from: "2026-11-01" },
        },
        totalRow("equity", "1370.00"),
        totalRow("net-worth", "1370.00"),
        totalRow("liabilities-and-equity", "1450.00"),
        totalRow("difference", "0.00", "check"),
      ],
      tiles: [
        { key: "assets", figure: "1450.00" },
        { key: "liabilities", figure: "80.00" },
        { key: "net-worth", figure: "1370.00" },
      ],
      currencies: [currency, euro],
      notes: {
        leftOut: [{ commodity: euro, accounts: 1, on: null }],
        converted: [],
        closingLeftOut: false,
        ignored: [],
        cashLinesLeftOut: false,
      },
    });
  }

  /**
   * The balance sheet in one currency, as asked: the euro account converted into it, at a
   * made-up 1.08, and what that gained shown as a line.
   */
  function convertedBalanceSheet(query: ReportQuery, column: ReportColumn): ReportView {
    const shownIn = query.currency === euro.code ? euro : currency;
    return view(query, {
      measure: "balance",
      layout: "tree",
      columns: [column],
      currency: shownIn,
      currencies: [shownIn, shownIn.id === euro.id ? currency : euro],
      rows: [
        section("assets"),
        accountRow("assets", "Assets", 0, ["1558.00"], {
          hasChildren: true,
          drill: { type: "register", account: "Assets", subaccounts: true, with: [] },
        }),
        accountRow("assets", "Assets:Checking", 1, ["1500.00"]),
        accountRow("assets", "Assets:Cash", 1, ["-50.00"]),
        accountRow("assets", "Assets:Euro account", 1, ["108.00"], { converted: true }),
        totalRow("assets", "1558.00"),
        section("liabilities"),
        accountRow("liabilities", "Liabilities", 0, ["80.00"], {
          hasChildren: true,
          drill: { type: "register", account: "Liabilities", subaccounts: true, with: [] },
        }),
        accountRow("liabilities", "Liabilities:Credit card", 1, ["80.00"]),
        totalRow("liabilities", "80.00"),
        section("equity"),
        {
          ...totalRow("earnings", "1370.00", "line"),
          drill: { type: "report", report: "income-statement", from: "2026-11-01" },
        },
        totalRow("currency-gains", "108.00", "line"),
        totalRow("equity", "1478.00"),
        totalRow("net-worth", "1478.00"),
        totalRow("liabilities-and-equity", "1558.00"),
        totalRow("difference", "0.00", "check"),
      ],
      tiles: [
        { key: "assets", figure: "1558.00" },
        { key: "liabilities", figure: "80.00" },
        { key: "net-worth", figure: "1478.00" },
      ],
      notes: {
        leftOut: [],
        converted: [euro],
        closingLeftOut: false,
        ignored: [],
        cashLinesLeftOut: false,
      },
    });
  }

  function trialBalance(query: ReportQuery): ReportView {
    const { to } = balanceColumn(query);
    const side = (kind: "debit" | "credit"): ReportColumn => ({
      kind,
      from: to,
      to,
      terms: `to:${to}`,
      period: null,
    });
    const both = (debit: string | null, credit: string | null) => [debit, credit];
    return view(query, {
      measure: "balance",
      layout: "debit_credit",
      columns: [side("debit"), side("credit")],
      rows: [
        accountRow("accounts", "Assets:Checking", 0, both("1500.00", null)),
        accountRow("accounts", "Assets:Cash", 0, both(null, "50.00")),
        accountRow("accounts", "Liabilities:Credit card", 0, both(null, "80.00")),
        accountRow("accounts", "Equity:Opening balances", 0, both(null, "1504.20"), {
          drill: null,
        }),
        accountRow("accounts", "Expenses:Groceries", 0, both("54.20", null)),
        accountRow("accounts", "Expenses:Dining out", 0, both("80.00", null)),
        { ...totalRow("accounts", "1634.20"), figures: ["1634.20", "1634.20"] },
        { ...totalRow("debits-less-credits", "0.00", "check"), figures: ["0.00", null] },
      ],
      tiles: [
        { key: "debits", figure: "1634.20" },
        { key: "credits", figure: "1634.20" },
      ],
    });
  }

  function cashFlow(query: ReportQuery): ReportView {
    const { from, to } = datesOf(query, false);
    const cash = (query.cash.length > 0 ? query.cash : ["Assets:Checking"]).map(refOf);
    const spent = spending(from, to, query.filter);
    const total = [...spent.values()].reduce((sum, cents) => sum + cents, 0);
    const with_ = cash.map((account) => account.id);
    return view(query, {
      measure: "flow",
      layout: "tree",
      columns: [{ kind: "period", from, to, terms: `from:${from} to:${to}`, period: null }],
      rows: [
        totalRow("opening-cash", "1634.20", "line"),
        section("day-to-day"),
        accountRow("day-to-day", "Expenses", 0, [decimal(-total)], {
          hasChildren: false,
          drill: { type: "register", account: "Expenses", subaccounts: true, with: with_ },
        }),
        totalRow("day-to-day", decimal(-total)),
        totalRow("net-change", decimal(-total)),
        totalRow("closing-cash", decimal(163420 - total), "line"),
        totalRow("cash-difference", "0.00", "check"),
      ],
      tiles: [
        { key: "opening-cash", figure: "1634.20" },
        { key: "net-change", figure: decimal(-total) },
        { key: "closing-cash", figure: decimal(163420 - total) },
      ],
      cash,
    });
  }

  /**
   * The book at a glance: nothing earned this year, the November spending on groceries and
   * dining out, net worth as the balance sheet has it, and a budget that plans 300.00 for
   * November, 50.00 of it for groceries.
   */
  function overview(): OverviewView {
    const counts = waiting();
    const months: OverviewMonth[] = Array.from({ length: 12 }, (_, at) => {
      const month = at === 0 ? 12 : at;
      const year = at === 0 ? 2025 : 2026;
      const from = `${year}-${String(month).padStart(2, "0")}-01`;
      const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
      return {
        from,
        to: at === 11 ? REPORT_DAY : `${from.slice(0, 8)}${last}`,
        income: "0.00",
        spending: at === 11 ? "134.20" : "0.00",
      };
    });
    return {
      today: REPORT_DAY,
      currency,
      netWorth: "1370.00",
      netWorthBefore: "0.00",
      yearBegan: "2026-01-01",
      thisMonth: months[11] as OverviewMonth,
      lastMonth: months[10] as OverviewMonth,
      budget: {
        id: "budget-2026",
        name: "Household 2026",
        from: "2026-11-01",
        to: "2026-11-30",
        planned: "300.00",
        spent: "134.20",
        left: "165.80",
      },
      netWorthByMonth: months.map((month, at) => ({
        on: month.to,
        figure: at === 11 ? "1370.00" : at === 10 ? "1504.20" : "0.00",
      })),
      months,
      categories: [
        { account: refOf("Expenses:Dining out"), figure: "80.00" },
        { account: refOf("Expenses:Groceries"), figure: "54.20" },
      ],
      attention: {
        waitingLines: counts.waitingLines,
        documentsToReview: counts.documentsToReview,
        dueSchedules: counts.dueSchedules,
        overBudget: [{ account: refOf("Expenses:Groceries"), planned: "50.00", spent: "54.20" }],
        investments: counts.investmentAttention ?? 0,
        overdueInvoices: counts.business?.overdueInvoices ?? 0,
        billsDue: counts.business?.billsDue ?? 0,
        salesDrafts: counts.business?.salesDrafts ?? 0,
        purchaseDrafts: counts.business?.purchaseDrafts ?? 0,
        unallocatedPayments: counts.business?.unallocatedPayments ?? 0,
      },
      investments: counts.investments ?? null,
      business: counts.business?.figures ?? null,
      leftOut: [{ commodity: euro, accounts: 1, on: null }],
    };
  }

  return {
    dispatch: (command) => {
      switch (command.type) {
        case "setYearStart":
          yearStart = command.yearStart;
          return { type: "yearStartSet", yearStart };
        case "saveReport": {
          const name = nameOf(command.name);
          savedCount += 1;
          const id = `saved-${savedCount}`;
          saved = [
            ...saved,
            { id, name, notes: command.notes.trim(), definition: kept(command.definition) },
          ];
          return { type: "reportSaved", id };
        }
        case "editReport": {
          const found = savedOf(command.id);
          const name = command.name === undefined ? found.name : nameOf(command.name, found.id);
          saved = saved.map((report) =>
            report.id === found.id
              ? {
                  ...report,
                  name,
                  notes: command.notes?.trim() ?? report.notes,
                  definition: command.definition ? kept(command.definition) : report.definition,
                }
              : report,
          );
          return { type: "reportEdited", id: found.id };
        }
        case "deleteReport":
          savedOf(command.id);
          saved = saved.filter((report) => report.id !== command.id);
          return { type: "reportDeleted", id: command.id };
        default:
          return null;
      }
    },
    query: (query) => {
      switch (query.type) {
        case "reports":
          return {
            type: "reports",
            yearStart,
            statements: [
              { id: "balance-sheet", measure: "balance", group: "statements" },
              { id: "income-statement", measure: "flow", group: "statements" },
              { id: "cash-flow", measure: "flow", group: "statements" },
              { id: "trial-balance", measure: "balance", group: "statements" },
              { id: "budget", measure: "flow", group: "statements" },
              { id: "sales-tax", measure: "flow", group: "tax" },
              { id: "tax-lines", measure: "flow", group: "tax" },
            ],
            saved: [...saved]
              .sort((a, b) => a.name.localeCompare(b.name))
              .map((report) => ({
                id: report.id,
                name: report.name,
                notes: report.notes,
                kind: report.definition.kind,
                report: report.definition.kind === "exploration" ? null : report.definition.report,
              })),
          };
        case "report": {
          switch (query.report) {
            case "income-statement":
              return { type: "report", ...incomeStatement(query) };
            case "balance-sheet":
              return { type: "report", ...balanceSheet(query) };
            case "trial-balance":
              return { type: "report", ...trialBalance(query) };
            case "cash-flow":
              return { type: "report", ...cashFlow(query) };
            case "sales-tax":
              return { type: "report", ...salesTax(query) };
            case "tax-lines":
              return { type: "report", ...taxLines(query) };
            default:
              throw failure("report.not_found", { report: query.report });
          }
        }
        case "overview":
          return { type: "overview", ...overview() };
        case "explore":
          return { type: "explore", ...exploreOf(query, refOf, currency) };
        case "savedReport":
          return { type: "savedReport", ...savedOf(query.id) };
        case "reconciliationReport":
          return { type: "reconciliationReport", ...reconciliationReport(query) };
        default:
          return null;
      }
    },
  };
}
