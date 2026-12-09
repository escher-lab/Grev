// A schedule as the editor holds it, and in words.
//
// The editor speaks of where the money comes from and where it goes, not of debits and
// credits: one account each and a single amount for the usual case, or several on either
// side, each with its own amount, for a payment split across accounts.

import type {
  CommodityView,
  Frequency,
  RepeatView,
  ScheduleEntryKind,
  ScheduleInput,
  ScheduleView,
  TransactionView,
  WeekendRule,
} from "../../engine";
import { formatAmount } from "../../format/amount";
import { evaluateFigure, formatDate, toMinor } from "../../format/entry";
import type { Translate } from "../../i18n";

export interface DraftRow {
  /** Stable while the editor is open, for React. */
  key: string;
  /** The split being kept, for a schedule being changed. */
  id?: string;
  /** An account id, or empty until one is chosen. */
  account: string;
  /** What was typed, without a sign. Only used where a side has more than one account. */
  amount: string;
}

export type Ends = "never" | "after" | "on";

export interface ScheduleDraft {
  /** The schedule being changed; absent for a new one. */
  id?: string;
  description: string;
  /** The code of the currency its amounts are in. */
  currency: string;
  from: DraftRow[];
  to: DraftRow[];
  /** The amount where it comes from one account and goes to one. */
  amount: string;
  startsOn: string;
  every: Frequency;
  interval: string;
  /** The day of the month, or null for its last day. */
  monthDay: number | null;
  weekend: WeekendRule;
  ends: Ends;
  times: string;
  endsOn: string;
  entry: ScheduleEntryKind;
  daysAhead: string;
  enabled: boolean;
}

let counter = 0;
const newKey = () => `row-${++counter}`;

export const blankRow = (): DraftRow => ({ key: newKey(), account: "", amount: "" });

/** Whether it comes from one account and goes to one, with one amount. */
export function isSimple(draft: ScheduleDraft): boolean {
  return draft.from.length === 1 && draft.to.length === 1;
}

/** A new schedule, monthly from `startsOn`. */
export function emptyDraft(startsOn: string, currency: string): ScheduleDraft {
  return {
    description: "",
    currency,
    from: [blankRow()],
    to: [blankRow()],
    amount: "",
    startsOn,
    every: "monthly",
    interval: "1",
    monthDay: dayOf(startsOn),
    weekend: "keep",
    ends: "never",
    times: "",
    endsOn: "",
    entry: "ask",
    daysAhead: "0",
    enabled: true,
  };
}

/** A schedule as stored, to change. */
export function draftFromSchedule(view: ScheduleView, locale: string): ScheduleDraft {
  const rows = splitRows(
    view.splits.map((split) => ({ id: split.id, account: split.account.id, amount: split.amount })),
    view.currency,
    locale,
  );
  const repeat = view.repeat;
  return {
    id: view.id,
    description: view.description,
    currency: view.currency.code,
    ...rows,
    startsOn: view.startsOn,
    every: repeat.every,
    interval: String(repeat.interval),
    monthDay: repeat.monthDay,
    weekend: repeat.weekend,
    ends: repeat.times !== null ? "after" : repeat.endsOn !== null ? "on" : "never",
    times: repeat.times !== null ? String(repeat.times) : "",
    endsOn: repeat.endsOn ?? "",
    entry: view.entry,
    daysAhead: String(view.daysAhead),
    enabled: view.enabled,
  };
}

/** A new schedule that repeats a transaction, from the same day next month. */
export function draftFromTransaction(view: TransactionView, locale: string): ScheduleDraft {
  const rows = splitRows(
    view.splits.map((split) => ({ account: split.accountId, amount: split.value })),
    view.currency,
    locale,
  );
  const startsOn = nextMonth(view.date);
  return {
    ...emptyDraft(startsOn, view.currency.code),
    description: view.description,
    ...rows,
  };
}

/** Splits as rows: what goes to an account, debits, and what comes from one, credits. */
function splitRows(
  splits: { id?: string; account: string; amount: string }[],
  currency: CommodityView,
  locale: string,
): Pick<ScheduleDraft, "from" | "to" | "amount"> {
  const row = (split: { id?: string; account: string; amount: string }): DraftRow => ({
    key: newKey(),
    ...(split.id ? { id: split.id } : {}),
    account: split.account,
    amount: formatAmount(split.amount, currency, { locale }).magnitude,
  });
  const to = splits.filter((split) => !split.amount.startsWith("-")).map(row);
  const from = splits.filter((split) => split.amount.startsWith("-")).map(row);
  const simple = from.length === 1 && to.length === 1;
  return {
    from: from.length > 0 ? from : [blankRow()],
    to: to.length > 0 ? to : [blankRow()],
    amount: simple ? (to[0]?.amount ?? "") : "",
  };
}

/** What stops a draft being saved. */
export type DraftProblem =
  | { kind: "description" }
  | { kind: "account"; row: string }
  | { kind: "amount"; row: string }
  | { kind: "unbalanced"; by: bigint }
  | { kind: "pattern" };

/** The schedule a draft describes, or what stops it. */
export function toInput(
  draft: ScheduleDraft,
  scale: number,
  locale: string,
): { input: ScheduleInput } | { problem: DraftProblem } {
  if (draft.description.trim() === "") {
    return { problem: { kind: "description" } };
  }
  for (const row of [...draft.to, ...draft.from]) {
    if (row.account === "") {
      return { problem: { kind: "account", row: row.key } };
    }
  }
  const read = (text: string) => {
    const figure = evaluateFigure(text, scale, locale);
    return figure === null || figure.startsWith("-") ? null : figure;
  };

  const splits: ScheduleInput["splits"] = [];
  if (isSimple(draft)) {
    const amount = read(draft.amount);
    const [to] = draft.to;
    const [from] = draft.from;
    if (amount === null || !to || !from) {
      return { problem: { kind: "amount", row: "simple" } };
    }
    splits.push(split(to, amount), split(from, negate(amount)));
  } else {
    let total = 0n;
    for (const row of draft.to) {
      const amount = read(row.amount);
      if (amount === null) {
        return { problem: { kind: "amount", row: row.key } };
      }
      total += toMinor(amount, scale) ?? 0n;
      splits.push(split(row, amount));
    }
    for (const row of draft.from) {
      const amount = read(row.amount);
      if (amount === null) {
        return { problem: { kind: "amount", row: row.key } };
      }
      total -= toMinor(amount, scale) ?? 0n;
      splits.push(split(row, negate(amount)));
    }
    if (total !== 0n) {
      return { problem: { kind: "unbalanced", by: total < 0n ? -total : total } };
    }
  }

  const repeat = repeatOf(draft);
  if (repeat === null) {
    return { problem: { kind: "pattern" } };
  }
  return {
    input: {
      description: draft.description.trim(),
      currency: draft.currency,
      splits,
      startsOn: draft.startsOn,
      repeat,
      entry: draft.entry,
      daysAhead: Math.max(0, Math.min(366, Number.parseInt(draft.daysAhead, 10) || 0)),
      enabled: draft.enabled,
    },
  };
}

function split(row: DraftRow, amount: string): ScheduleInput["splits"][number] {
  return { ...(row.id ? { id: row.id } : {}), account: row.account, amount };
}

/** How a draft repeats, or null while a figure in it cannot be read. */
export function repeatOf(draft: ScheduleDraft): RepeatView | null {
  const interval = Number.parseInt(draft.interval, 10);
  if (draft.every !== "once" && !(interval >= 1)) {
    return null;
  }
  const times = Number.parseInt(draft.times, 10);
  if (draft.ends === "after" && !(times >= 1)) {
    return null;
  }
  if (draft.ends === "on" && !/^\d{4}-\d{2}-\d{2}$/.test(draft.endsOn)) {
    return null;
  }
  if (!/^\d{4}-\d{2}-\d{2}$/.test(draft.startsOn)) {
    return null;
  }
  return {
    every: draft.every,
    interval: draft.every === "once" ? 1 : interval,
    monthDay: draft.every === "monthly" ? draft.monthDay : null,
    weekend: draft.weekend,
    times: draft.ends === "after" ? times : null,
    endsOn: draft.ends === "on" ? draft.endsOn : null,
  };
}

/** How something repeats, in words. */
export function describeRepeat(t: Translate, repeat: RepeatView, locale: string): string {
  const interval = repeat.interval;
  let words: string;
  switch (repeat.every) {
    case "once":
      words = t("repeat.once");
      break;
    case "daily":
      words = t("repeat.daily", { interval });
      break;
    case "weekly":
      words = t("repeat.weekly", { interval });
      break;
    case "monthly":
      words =
        repeat.monthDay === null
          ? t("repeat.monthlyLast", { interval })
          : t("repeat.monthly", { interval, day: repeat.monthDay });
      break;
    case "yearly":
      words = t("repeat.yearly", { interval });
      break;
  }
  if (repeat.weekend !== "keep") {
    words += `, ${t(repeat.weekend === "before" ? "repeat.before" : "repeat.after")}`;
  }
  if (repeat.times !== null) {
    words += `, ${t("repeat.times", { count: repeat.times })}`;
  } else if (repeat.endsOn !== null) {
    words += `, ${t("repeat.until", { date: formatDate(repeat.endsOn, locale) })}`;
  }
  return words;
}

/** Canonical decimal text with the opposite sign. */
function negate(amount: string): string {
  if (/^-?0*\.?0*$/.test(amount)) {
    return amount.replace("-", "");
  }
  return amount.startsWith("-") ? amount.slice(1) : `-${amount}`;
}

/** The day of the month of a date written YYYY-MM-DD. */
export function dayOf(date: string): number | null {
  const day = Number.parseInt(date.slice(8, 10), 10);
  return day >= 1 && day <= 31 ? day : null;
}

/** The same day next month, or the month's last where it is shorter. */
export function nextMonth(date: string): string {
  const [year = 2000, month = 1, day = 1] = date
    .split("-")
    .map((part) => Number.parseInt(part, 10));
  const next = new Date(Date.UTC(year, month, 1));
  const last = new Date(Date.UTC(next.getUTCFullYear(), next.getUTCMonth() + 1, 0)).getUTCDate();
  next.setUTCDate(Math.min(day, last));
  return next.toISOString().slice(0, 10);
}

/** What entering made of schedules that make invoices, in words: how many were issued, and
 * how many wait as drafts. Nothing where none did. Each is a clause of a status line. */
export function invoiceWords(
  t: Translate,
  entered: { invoices: number; drafts: number },
): string[] {
  const words: string[] = [];
  if (entered.invoices > 0) {
    words.push(t("schedules.invoicesIssued", { count: entered.invoices }));
  }
  if (entered.drafts > 0) {
    words.push(t("schedules.invoicesDrafted", { count: entered.drafts }));
  }
  return words;
}
