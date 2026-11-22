// The stand-in engine's reports: the statements to list, the financial year, answers for an
// income statement, a balance sheet, a trial balance and a cash flow, and the Overview.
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
  Outcome,
  OverviewMonth,
  OverviewView,
  Query,
  ReportColumn,
  ReportQuery,
  ReportRow,
  ReportView,
} from "../engine";

/** The day the stand-in's reports count from. */
export const REPORT_DAY = "2026-11-21";

/** What waits for the reader, as the stand-in's session counts it. */
export interface Waiting {
  waitingLines: number;
  documentsToReview: number;
  dueSchedules: number;
}

export interface FakeReports {
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
}

/** What was spent, by account, with the transaction's words, as the ledger holds it. */
const SPENT = [
  { account: "Expenses:Groceries", date: "2026-11-14", description: "Weekly shop", cents: 5420 },
  { account: "Expenses:Dining out", date: "2026-11-15", description: "Dinner", cents: 8000 },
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

export function fakeReports(
  refOf: (path: string) => AccountRef,
  currency: CommodityView,
  euro: CommodityView,
  waiting: () => Waiting = () => ({ waitingLines: 0, documentsToReview: 0, dueSchedules: 0 }),
): FakeReports {
  let yearStart = "01-01";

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
      notes: { leftOut: [], closingLeftOut: false, ignored: [], cashLinesLeftOut: false },
      filter: query.filter,
      cash: [],
      budget: null,
      budgets: [],
      ...shape,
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
      notes: {
        leftOut: [{ commodity: euro, accounts: 1 }],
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
        ...waiting(),
        overBudget: [{ account: refOf("Expenses:Groceries"), planned: "50.00", spent: "54.20" }],
      },
      leftOut: [{ commodity: euro, accounts: 1 }],
    };
  }

  return {
    dispatch: (command) => {
      if (command.type === "setYearStart") {
        yearStart = command.yearStart;
        return { type: "yearStartSet", yearStart };
      }
      return null;
    },
    query: (query) => {
      switch (query.type) {
        case "reports":
          return {
            type: "reports",
            yearStart,
            statements: [
              { id: "balance-sheet", measure: "balance" },
              { id: "income-statement", measure: "flow" },
              { id: "cash-flow", measure: "flow" },
              { id: "trial-balance", measure: "balance" },
              { id: "budget", measure: "flow" },
            ],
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
            default:
              throw failure("report.not_found", { report: query.report });
          }
        }
        case "overview":
          return { type: "overview", ...overview() };
        default:
          return null;
      }
    },
  };
}
