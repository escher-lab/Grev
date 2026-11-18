// A CSV layout as the person sets it: each column of the file given a role. The engine
// keeps a layout as which column holds the date, the amount and so on; here the same thing
// is seen column by column, as the preview shows a file.

import type { AmountColumns, CsvLayoutView } from "../../engine";

export type ColumnRole =
  | "ignore"
  | "date"
  | "amount"
  | "moneyIn"
  | "moneyOut"
  | "direction"
  | "payee"
  | "memo"
  | "number"
  | "reference"
  | "balance";

export const ROLES: readonly ColumnRole[] = [
  "ignore",
  "date",
  "amount",
  "moneyIn",
  "moneyOut",
  "direction",
  "payee",
  "memo",
  "number",
  "reference",
  "balance",
];

/** Roles only one column can hold. Description and memo may be made of several. */
const SINGLE: readonly ColumnRole[] = [
  "date",
  "amount",
  "moneyIn",
  "moneyOut",
  "direction",
  "number",
  "reference",
  "balance",
];

/** The marker values that mean money out, when the person points to a direction column. */
const DEFAULT_OUT = ["D", "DR", "DB", "Debit", "S", "Soll"];

/** Each of a file's columns, with its role in the layout. */
export function rolesOf(layout: CsvLayoutView, columns: number): ColumnRole[] {
  const roles: ColumnRole[] = Array.from({ length: columns }, () => "ignore");
  const give = (column: number | null, role: ColumnRole) => {
    if (column !== null && column < columns) {
      roles[column] = role;
    }
  };
  for (const column of layout.payee) {
    give(column, "payee");
  }
  for (const column of layout.memo) {
    give(column, "memo");
  }
  give(layout.number, "number");
  give(layout.reference, "reference");
  give(layout.balance, "balance");
  give(layout.date, "date");
  const amount = layout.amount;
  switch (amount.type) {
    case "signed":
      give(amount.column, "amount");
      break;
    case "inOut":
      give(amount.moneyIn, "moneyIn");
      give(amount.moneyOut, "moneyOut");
      break;
    case "marked":
      give(amount.column, "amount");
      give(amount.marker, "direction");
      break;
    case "missing":
      break;
  }
  return roles;
}

/**
 * The roles with one column given a new one. A role only one column can hold leaves the
 * column that held it; and an amount in one column, and money in and out in two, exclude
 * each other. Kept as roles while the person works, since money out chosen before money
 * in is half of a pair a layout cannot yet hold.
 */
export function assignRole(
  current: readonly ColumnRole[],
  column: number,
  role: ColumnRole,
): ColumnRole[] {
  let roles = [...current];
  const clear = (...gone: ColumnRole[]) => {
    roles = roles.map((held) => (gone.includes(held) ? "ignore" : held));
  };
  if (SINGLE.includes(role)) {
    clear(role);
  }
  if (role === "amount") {
    clear("moneyIn", "moneyOut");
  }
  if (role === "moneyIn" || role === "moneyOut") {
    clear("amount", "direction");
  }
  if (role === "direction") {
    clear("moneyIn", "moneyOut");
  }
  roles[column] = role;
  return roles;
}

/** The layout with one column given a new role. */
export function withRole(
  layout: CsvLayoutView,
  columns: number,
  column: number,
  role: ColumnRole,
): CsvLayoutView {
  return fromRoles(layout, assignRole(rolesOf(layout, columns), column, role));
}

/** Whether a change to a layout reads the file into different columns. */
export function reshapes(change: Partial<CsvLayoutView>): boolean {
  return (
    change.delimiter !== undefined ||
    change.skip !== undefined ||
    change.header !== undefined ||
    change.encoding !== undefined
  );
}

/** A layout from each column's role, keeping everything else about `base`. */
export function fromRoles(base: CsvLayoutView, roles: readonly ColumnRole[]): CsvLayoutView {
  const one = (role: ColumnRole): number | null => {
    const at = roles.indexOf(role);
    return at < 0 ? null : at;
  };
  const every = (role: ColumnRole): number[] =>
    roles.flatMap((held, at) => (held === role ? [at] : []));
  const amountColumn = one("amount");
  const direction = one("direction");
  const moneyIn = one("moneyIn");
  const moneyOut = one("moneyOut");
  let amount: AmountColumns = { type: "missing" };
  if (amountColumn !== null && direction !== null) {
    amount = {
      type: "marked",
      column: amountColumn,
      marker: direction,
      out: base.amount.type === "marked" ? base.amount.out : DEFAULT_OUT,
    };
  } else if (amountColumn !== null) {
    amount = { type: "signed", column: amountColumn };
  } else if (moneyIn !== null && moneyOut !== null) {
    amount = { type: "inOut", moneyIn, moneyOut };
  }
  return {
    ...base,
    date: one("date"),
    amount,
    payee: every("payee"),
    memo: every("memo"),
    number: one("number"),
    reference: one("reference"),
    balance: one("balance"),
  };
}

/** A file's bytes as base64, as the engine takes them. */
export function toBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let at = 0; at < bytes.length; at += chunk) {
    binary += String.fromCharCode(...bytes.subarray(at, at + chunk));
  }
  return btoa(binary);
}
