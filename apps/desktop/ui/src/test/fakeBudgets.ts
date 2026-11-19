// The stand-in engine's budgets: one for 2026, by the month, planning groceries and pay.
// What actually happened is a fixed set of figures by account and month, so the tests do not
// depend on the stand-in's own transactions, nor on the clock.

import type {
  AccountRef,
  Answer,
  BudgetQuery,
  BudgetRowView,
  BudgetSummary,
  BudgetView,
  Command,
  CommodityView,
  ErrorReport,
  Outcome,
  Query,
} from "../engine";

/** The day the stand-in counts budgets from: November 2026, the eleventh month. */
export const BUDGET_DAY = "2026-11-18";

export interface FakeBudgets {
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
}

interface FakeBudget {
  summary: Omit<BudgetSummary, "lines">;
  /** What is planned for each account, by its path, one amount for each period. */
  lines: Map<string, string[]>;
}

/** What happened, as a person reads it, by account and month. */
const ACTUALS: Record<string, Record<string, string>> = {
  "Income:Salary": { "2026-10": "3850.00", "2026-11": "3850.00" },
  "Expenses:Groceries": { "2026-10": "380.00", "2026-11": "420.50" },
  "Expenses:Dining out": { "2026-11": "23.10" },
};

/** The accounts a budget can show, in the chart's order; groups first. */
const CHART = [
  "Income",
  "Income:Salary",
  "Assets",
  "Assets:Checking",
  "Assets:Cash",
  "Liabilities",
  "Liabilities:Credit card",
  "Expenses",
  "Expenses:Groceries",
  "Expenses:Dining out",
];
const GROUPS = new Set(["Income", "Assets", "Liabilities", "Expenses"]);

const MONTHS = { month: 1, quarter: 3, year: 12 } as const;

const cents = (amount: string): number => Math.round(Number(amount) * 100);
const decimal = (value: number): string => (value / 100).toFixed(2);

function monthAfter(start: string, months: number, day: 0 | 1): string {
  const [year = 2026, month = 1] = start.split("-").map(Number);
  return new Date(Date.UTC(year, month - 1 + months, day)).toISOString().slice(0, 10);
}

function failure(code: string, details: Record<string, string> = {}): ErrorReport {
  return { code, message: code, details };
}

export function fakeBudgets(
  refOf: (path: string) => AccountRef,
  currency: CommodityView,
  withBudget: boolean,
): FakeBudgets {
  const ref = (path: string): AccountRef =>
    path.startsWith("Income")
      ? { id: path, path, kind: "income", commodity: currency }
      : refOf(path);
  const summaryOf = (
    id: string,
    name: string,
    period: BudgetSummary["period"],
    startsOn: string,
    periods: number,
  ): FakeBudget["summary"] => ({
    id,
    name,
    notes: "",
    period,
    startsOn,
    periods,
    endsOn: monthAfter(startsOn, periods * MONTHS[period], 0),
  });

  let made = 1;
  let budgets: FakeBudget[] = withBudget
    ? [
        {
          summary: summaryOf("budget-1", "2026", "month", "2026-01-01", 12),
          lines: new Map([
            ["Income:Salary", Array<string>(12).fill("3850.00")],
            ["Expenses:Groceries", Array<string>(12).fill("400.00")],
          ]),
        },
      ]
    : [];

  const find = (id: string): FakeBudget => {
    const found = budgets.find((budget) => budget.summary.id === id);
    if (!found) {
      throw failure("budget.not_found", { id });
    }
    return found;
  };

  const summary = (budget: FakeBudget): BudgetSummary => ({
    ...budget.summary,
    lines: budget.lines.size,
  });

  function view(budget: FakeBudget, query: BudgetQuery): BudgetView {
    const { period, startsOn, periods } = budget.summary;
    const step = MONTHS[period];
    const monthsIn = (date: string) => {
      const [year = 2026, month = 1] = date.split("-").map(Number);
      const [startYear = 2026, startMonth = 1] = startsOn.split("-").map(Number);
      return (year - startYear) * 12 + (month - startMonth);
    };
    const today = Math.floor(monthsIn(BUDGET_DAY) / step);
    const current = today >= 0 && today < periods ? today : null;
    const asked = Math.min(query.period ?? Math.max(0, Math.min(today, periods - 1)), periods - 1);
    const perYear = 12 / step;
    const [first, last] =
      query.span === "year"
        ? [asked - (asked % perYear), Math.min(asked - (asked % perYear) + perYear, periods) - 1]
        : [asked, asked];
    const from = monthAfter(startsOn, first * step, 1);
    const to = monthAfter(startsOn, (last + 1) * step, 0);
    const months = Array.from({ length: (last - first + 1) * step }, (_, index) =>
      monthAfter(from, index, 1).slice(0, 7),
    );

    const planned = (path: string) =>
      (budget.lines.get(path) ?? [])
        .slice(first, last + 1)
        .reduce((sum, amount) => sum + cents(amount), 0);
    const actual = (path: string) =>
      months.reduce((sum, month) => sum + cents(ACTUALS[path]?.[month] ?? "0"), 0);
    const chart = [...CHART, ...[...budget.lines.keys()].filter((path) => !CHART.includes(path))];
    const own = (path: string) =>
      !GROUPS.has(path) && (budget.lines.has(path) || actual(path) !== 0);
    const shown = (path: string): boolean =>
      own(path) || chart.some((other) => other.startsWith(`${path}:`) && own(other));
    const figures = (path: string): [number, number] =>
      GROUPS.has(path)
        ? chart
            .filter((other) => other.startsWith(`${path}:`) && own(other))
            .reduce<[number, number]>(
              ([budgeted, done], other) => [budgeted + planned(other), done + actual(other)],
              [0, 0],
            )
        : [planned(path), actual(path)];

    const rows: BudgetRowView[] = chart.filter(shown).map((path) => {
      const [budgeted, done] = figures(path);
      return {
        account: GROUPS.has(path)
          ? {
              id: path,
              path,
              kind: path === "Income" ? "income" : "expense",
              commodity: currency,
            }
          : ref(path),
        depth: path.split(":").length - 1,
        hasChildren: GROUPS.has(path),
        planned: budget.lines.has(path),
        flow: path.startsWith("Income") ? "income" : "spending",
        budget: decimal(budgeted),
        actual: decimal(done),
        left: decimal(budgeted - done),
        amounts: budget.lines.get(path) ?? [],
      };
    });
    const sum = (prefix: string) =>
      chart
        .filter((path) => path.startsWith(prefix) && !GROUPS.has(path))
        .reduce<[number, number]>(
          ([budgeted, done], path) => [budgeted + planned(path), done + actual(path)],
          [0, 0],
        );
    const [incomePlanned, incomeDone] = sum("Income:");
    const [spendingPlanned, spendingDone] = sum("Expenses:");
    return {
      budget: summary(budget),
      today: BUDGET_DAY,
      current,
      span: query.span,
      first,
      last,
      from,
      to,
      baseCurrency: currency,
      income: { budget: decimal(incomePlanned), actual: decimal(incomeDone) },
      spending: { budget: decimal(spendingPlanned), actual: decimal(spendingDone) },
      leftOut: 0,
      rows,
    };
  }

  return {
    dispatch(command) {
      switch (command.type) {
        case "createBudget": {
          made += 1;
          const id = `budget-${made}`;
          const startsOn =
            command.startsOn.length === 7 ? `${command.startsOn}-01` : command.startsOn;
          const lines = new Map<string, string[]>();
          if (command.fromLastYear) {
            lines.set("Income:Salary", Array<string>(command.periods).fill("3850.00"));
            lines.set("Expenses:Groceries", Array<string>(command.periods).fill("400.00"));
          }
          budgets = [
            ...budgets,
            {
              summary: summaryOf(id, command.name, command.period, startsOn, command.periods),
              lines,
            },
          ];
          return { type: "budgetCreated", id };
        }
        case "editBudget": {
          const budget = find(command.id);
          const input = command.budget;
          const startsOn = input.startsOn.length === 7 ? `${input.startsOn}-01` : input.startsOn;
          budget.summary = summaryOf(
            command.id,
            input.name,
            budget.summary.period,
            startsOn,
            input.periods,
          );
          for (const [path, amounts] of budget.lines) {
            budget.lines.set(path, amounts.slice(0, input.periods));
          }
          return { type: "budgetEdited", id: command.id };
        }
        case "deleteBudget":
          find(command.id);
          budgets = budgets.filter((budget) => budget.summary.id !== command.id);
          return { type: "budgetDeleted", id: command.id };
        case "setBudgetAmounts": {
          const budget = find(command.budget);
          if (command.amounts.length === 0) {
            budget.lines.delete(command.account);
          } else if (command.amounts.length !== budget.summary.periods) {
            throw failure("budget.amounts", { expected: String(budget.summary.periods) });
          } else {
            budget.lines.set(
              command.account,
              command.amounts.map((amount) => decimal(cents(amount))),
            );
          }
          return { type: "budgetAmountsSet", id: command.budget };
        }
        default:
          return null;
      }
    },

    query(query) {
      switch (query.type) {
        case "budgets":
          return {
            type: "budgets",
            budgets: [...budgets]
              .sort((a, b) => a.summary.name.localeCompare(b.summary.name))
              .map(summary),
          };
        case "budget":
          return { type: "budget", ...view(find(query.id), query) };
        default:
          return null;
      }
    },
  };
}
