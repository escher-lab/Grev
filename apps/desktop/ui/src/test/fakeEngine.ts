// A stand-in for the engine, for tests of the interface alone.
//
// It answers with fixed data and records what it was asked to do. The real engine's
// behaviour is tested in Rust; these tests are about what the interface shows and sends.

import type {
  AccountKind,
  AccountsView,
  AccountView,
  Answer,
  BookChanged,
  BookView,
  Command,
  CommodityView,
  CurrencyChoice,
  NewBookRequest,
  Outcome,
  Query,
  Session,
  Transport,
  UndoState,
} from "../engine";
import { Engine } from "../engine";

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
    depth: names.length - 1,
    hasChildren: false,
    balance,
    total: balance,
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

const SHOP = { command: "transaction.post", detail: "Weekly shop" };

export const BOOK: BookView = {
  id: "book",
  name: "Household",
  baseCurrency: USD,
  path: "C:/books/household",
  schemaVersion: 1,
  accountCount: ACCOUNTS.accounts.length,
  transactionCount: 3,
  createdAt: "2026-11-16T10:00:00Z",
  undo: { undo: SHOP, redo: null },
};

const CURRENCIES: CurrencyChoice[] = [
  { code: "EUR", name: "Euro", scale: 2 },
  { code: "GBP", name: "Pound sterling", scale: 2 },
  { code: "USD", name: "US dollar", scale: 2 },
];

export interface FakeEngine {
  engine: Engine;
  /** Every command the interface sent, oldest first. */
  dispatched: Command[];
  /** Every request to create a book. */
  created: NewBookRequest[];
  /** Tells the interface the book has changed, as the real engine does. */
  announceChange: () => void;
}

export function fakeEngine(options: { open?: boolean; canChooseBook?: boolean } = {}): FakeEngine {
  let book: BookView | null = options.open === false ? null : BOOK;
  let undo: UndoState = BOOK.undo;
  const dispatched: Command[] = [];
  const created: NewBookRequest[] = [];
  const listeners = new Set<(change: BookChanged) => void>();
  const session = (): Session => ({ book: book && { ...book, undo } });

  const transport: Transport = {
    canChooseBook: options.canChooseBook ?? true,
    session: async () => session(),
    currencies: async () => CURRENCIES,
    openBook: async () => {
      book = BOOK;
      return session();
    },
    createBook: async (request) => {
      created.push(request);
      book = { ...BOOK, name: request.name };
      return session();
    },
    closeBook: async () => {
      book = null;
      return session();
    },
    dispatch: async (command): Promise<Outcome> => {
      dispatched.push(command);
      if (command.type === "undo") {
        undo = { undo: null, redo: SHOP };
        return { result: { type: "undone", ...SHOP }, changeSet: null, touched: [], undo };
      }
      if (command.type === "redo") {
        undo = { undo: SHOP, redo: null };
        return { result: { type: "redone", ...SHOP }, changeSet: null, touched: [], undo };
      }
      return { result: { type: "nothingToUndo" }, changeSet: null, touched: [], undo };
    },
    query: async (query: Query): Promise<Answer> => {
      if (book === null) {
        throw new Error("No book is open.");
      }
      switch (query.type) {
        case "book":
          return { type: "book", ...book, undo };
        case "accounts":
          return { type: "accounts", ...ACCOUNTS };
        case "history":
          return { type: "history", entries: [], undo };
        case "verify":
          return { type: "verify", healthy: true, problems: [] };
      }
    },
    onChanged: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };

  return {
    engine: new Engine(transport),
    dispatched,
    created,
    announceChange: () => {
      const change: BookChanged = {
        changeSet: {
          id: "change",
          seq: 1,
          kind: "do",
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
    },
  };
}
