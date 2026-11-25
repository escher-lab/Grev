// The stand-in engine's trades: a brokerage holding a made-up share, NWT, bought twice, and
// the brokerage's cash beside it. Enough to show the share's register, preview and enter a
// trade of each kind, choose lots for a sale, change a trade, and set how cost is worked
// out. Its arithmetic is plain: the oldest lots first, unless lots are chosen.

import type {
  AccountInvestingView,
  AccountRef,
  AccountView,
  Answer,
  Command,
  CommodityView,
  CostBasis,
  ErrorReport,
  HoldingsView,
  Outcome,
  Query,
  RegisterQuery,
  RegisterRow,
  RegisterView,
  TaxRules,
  TradeInput,
  TradePartView,
  TradePreviewView,
  TradeSplitView,
} from "../engine";
import { canonical, toMinor } from "../format/entry";

export const NWT: CommodityView = {
  id: "nwt",
  kind: "security",
  code: "NWT",
  name: "Northwind Tools (made up)",
  scale: 4,
};

/** The accounts the stand-in adds to its chart when it invests. */
export const SHARES = "Assets:Brokerage:Northwind";
export const BROKERAGE_CASH = "Assets:Brokerage:Cash";
const DIVIDENDS = "Income:Dividends";
const OPENING = "Equity:Opening balances";

export interface FakeTrades {
  /** The accounts to add to the chart. */
  accounts: (usd: CommodityView) => AccountView[];
  register: (query: RegisterQuery) => RegisterView | null;
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
}

interface FakeTrade {
  id: string;
  input: TradeInput;
}

interface Lot {
  id: string;
  acquired: string;
  shares: bigint;
  cost: bigint;
}

function failure(code: string, details: Record<string, string> = {}): ErrorReport {
  return { code, message: code, details };
}

const shares4 = (text: string | undefined) => (text ? (toMinor(text, 4) ?? 0n) : 0n);
const cents = (text: string | undefined) => (text ? (toMinor(text, 2) ?? 0n) : 0n);

/** `a` times `b` over `c`, rounded half away from nought. */
function share(a: bigint, b: bigint, c: bigint): bigint {
  if (c === 0n) {
    return 0n;
  }
  const product = a * b;
  const negative = product < 0n !== c < 0n;
  const [p, q] = [product < 0n ? -product : product, c < 0n ? -c : c];
  const rounded = (2n * p + q) / (2n * q);
  return negative ? -rounded : rounded;
}

/** The smaller of two counts. Math.min takes no bigint. */
function smaller(a: bigint, b: bigint): bigint {
  if (a < b) {
    return a;
  }
  return b;
}

/** What shares cost or brought before fees: the total, or the shares at the price. */
function grossOf(input: TradeInput): bigint {
  if (input.total) {
    return cents(input.total);
  }
  const price = toMinor(input.price ?? "0", 6) ?? 0n;
  return share(shares4(input.shares), price, 100_000_000n);
}

/** What a trade does to the share account: its shares, and its value in dollars. */
function effect(input: TradeInput): { shares: bigint; value: bigint } {
  const fees = cents(input.fees);
  switch (input.kind) {
    case "buy":
    case "opening":
    case "reinvest":
      return { shares: shares4(input.shares), value: grossOf(input) + fees };
    case "sell":
      return { shares: -shares4(input.shares), value: -(grossOf(input) - fees) };
    case "return_of_capital":
      return { shares: 0n, value: -cents(input.total) };
    case "move":
      return { shares: -shares4(input.shares), value: 0n };
    default:
      return { shares: 0n, value: 0n };
  }
}

export function fakeTrades(usd: CommodityView): FakeTrades {
  let trades: FakeTrade[] = [
    {
      id: "trade-1",
      input: {
        kind: "buy",
        date: "2026-01-05",
        account: SHARES,
        shares: "10.0000",
        price: "100",
        cash: BROKERAGE_CASH,
        lots: [],
        description: "Buy 10 NWT",
      },
    },
    {
      id: "trade-2",
      input: {
        kind: "buy",
        date: "2026-02-05",
        account: SHARES,
        shares: "10.0000",
        price: "150",
        cash: BROKERAGE_CASH,
        lots: [],
        description: "Buy 10 NWT",
      },
    },
  ];
  let made = 2;
  let bookMethod: CostBasis = "fifo";
  let taxRules: TaxRules = "none";
  let accountMethod: CostBasis | null = null;
  let gainsAccounts: string[] = [];

  const ref = (path: string): AccountRef => ({
    id: path,
    path,
    kind: path.startsWith("Income")
      ? "income"
      : path.startsWith("Equity")
        ? "equity"
        : path.startsWith("Expenses")
          ? "expense"
          : "asset",
    commodity: path === SHARES ? NWT : usd,
  });
  const method = (): CostBasis => accountMethod ?? bookMethod;
  const ordered = (list: FakeTrade[]) =>
    [...list].sort((a, b) => a.input.date.localeCompare(b.input.date));

  /** The lots after the trades, and what one of them took from which lots. */
  function workOut(list: FakeTrade[], watching?: string) {
    const lots: Lot[] = [];
    let parts: { lot: Lot | null; shares: bigint; cost: bigint }[] = [];
    let short = 0n;
    for (const trade of ordered(list)) {
      const { input } = trade;
      if (input.kind === "buy" || input.kind === "opening" || input.kind === "reinvest") {
        const { shares, value } = effect(input);
        lots.push({
          id: `${trade.id}-lot`,
          acquired: input.acquired ?? input.date,
          shares,
          cost: value,
        });
        continue;
      }
      if (input.kind !== "sell" && input.kind !== "move") {
        continue;
      }
      let wanted = shares4(input.shares);
      const taken: { lot: Lot | null; shares: bigint; cost: bigint }[] = [];
      const take = (lot: Lot, asked: bigint) => {
        const amount = smaller(asked, lot.shares);
        if (amount <= 0n) {
          return;
        }
        const cost = amount === lot.shares ? lot.cost : share(lot.cost, amount, lot.shares);
        lot.shares -= amount;
        lot.cost -= cost;
        wanted -= amount;
        taken.push({ lot: { ...lot, shares: amount, cost }, shares: amount, cost });
      };
      if (method() === "chosen") {
        for (const choice of input.lots) {
          const lot = lots.find((candidate) => candidate.id === choice.lot);
          if (lot) {
            take(lot, smaller(shares4(choice.shares), wanted));
          }
        }
      }
      for (const lot of method() === "lifo" ? [...lots].reverse() : lots) {
        if (wanted > 0n) {
          take(lot, wanted);
        }
      }
      if (wanted > 0n) {
        taken.push({ lot: null, shares: wanted, cost: 0n });
        if (trade.id === watching) {
          short = wanted;
        }
      }
      if (trade.id === watching) {
        parts = taken;
      }
    }
    return { open: lots.filter((lot) => lot.shares > 0n), parts, short };
  }

  const held = (list: FakeTrade[]) =>
    list.reduce((sum, trade) => sum + effect(trade.input).shares, 0n);

  function check(input: TradeInput) {
    if (input.account !== SHARES) {
      throw failure("trade.not_security", { account: input.account });
    }
    const needsShares = input.kind !== "dividend" && input.kind !== "return_of_capital";
    if (needsShares && !input.shares) {
      throw failure("trade.needs", { field: "shares" });
    }
    const priced = ["buy", "sell", "reinvest", "opening"].includes(input.kind);
    if (priced && !input.price && !input.total) {
      throw failure("trade.needs", { field: "price" });
    }
    if ((input.kind === "dividend" || input.kind === "return_of_capital") && !input.total) {
      throw failure("trade.needs", { field: "total" });
    }
    if (input.kind !== "move" && input.kind !== "reinvest" && !input.cash) {
      throw failure("trade.needs", { field: input.kind === "opening" ? "equity" : "cash" });
    }
    if ((input.kind === "dividend" || input.kind === "reinvest") && !input.income) {
      throw failure("trade.needs", { field: "income" });
    }
    if (input.kind === "move" && !input.toAccount) {
      throw failure("trade.needs", { field: "to_account" });
    }
  }

  function preview(input: TradeInput, editing?: string): TradePreviewView {
    check(input);
    const others = trades.filter((trade) => trade.id !== editing);
    const before = workOut(others.filter((trade) => trade.input.date <= input.date));
    const after = workOut([...others, { id: "preview", input }], "preview");
    const { shares, value } = effect(input);
    const splits: TradeSplitView[] = [
      { account: ref(SHARES), shares: canonical(shares, 4), amount: canonical(value, 2) },
    ];
    const money = (path: string | undefined, amount: bigint) =>
      splits.push({ account: ref(path ?? ""), shares: null, amount: canonical(amount, 2) });
    if (input.kind === "dividend") {
      money(input.cash, cents(input.total));
      money(input.income, -cents(input.total));
    } else if (input.kind === "reinvest") {
      money(input.income, -value);
    } else if (input.kind === "move") {
      splits.push({
        account: ref(input.toAccount ?? ""),
        shares: canonical(-shares, 4),
        amount: canonical(0n, 2),
      });
    } else {
      money(input.cash, -value);
    }
    const sale = input.kind === "sell";
    const proceeds = -value;
    const parts: TradePartView[] = [];
    let given = 0n;
    after.parts.forEach((part, at) => {
      const brought =
        at + 1 === after.parts.length ? proceeds - given : share(proceeds, part.shares, -shares);
      given += brought;
      parts.push({
        lot: part.lot?.id ?? null,
        acquired: part.lot?.acquired ?? null,
        shares: canonical(part.shares, 4),
        cost: canonical(part.cost, 2),
        proceeds: sale ? canonical(brought, 2) : null,
        gain: sale ? canonical(brought - part.cost, 2) : null,
      });
    });
    const cost = after.parts.reduce((sum, part) => sum + part.cost, 0n);
    const warnings: string[] = [];
    const chosen = input.lots.reduce((sum, choice) => sum + shares4(choice.shares), 0n);
    if (chosen > -shares && input.lots.length > 0) {
      warnings.push("trade.lots_too_many");
    }
    if (after.short > 0n) {
      warnings.push("trade.more_than_held");
    }
    const heldBefore = held(others.filter((trade) => trade.input.date <= input.date));
    return {
      description: input.description ?? "",
      currency: usd,
      security: NWT,
      splits,
      parts,
      proceeds: sale ? canonical(proceeds, 2) : null,
      cost: sale ? canonical(cost, 2) : null,
      gain: sale ? canonical(proceeds - cost, 2) : null,
      heldBefore: canonical(heldBefore, 4),
      heldAfter: canonical(heldBefore + shares, 4),
      method: method(),
      openLots: before.open.map((lot) => ({
        lot: lot.id,
        acquired: lot.acquired,
        shares: canonical(lot.shares, 4),
        cost: canonical(lot.cost, 2),
        currency: usd,
      })),
      warnings,
    };
  }

  function register(query: RegisterQuery): RegisterView | null {
    if (query.account !== SHARES) {
      return null;
    }
    let balance = 0n;
    const rows: RegisterRow[] = ordered(trades).map((trade, index) => {
      const { shares, value } = effect(trade.input);
      balance += shares;
      return {
        transactionId: trade.id,
        index,
        date: trade.input.date,
        number: null,
        description: trade.input.description ?? "",
        memo: trade.input.memo ?? "",
        amount: canonical(shares, 4),
        balance: canonical(balance, 4),
        state: "unreconciled",
        other: {
          type: "account",
          id: trade.input.cash ?? DIVIDENDS,
          path: trade.input.cash ?? DIVIDENDS,
        },
        simple: false,
        documents: 0,
        account: null,
        commodity: null,
        value: canonical(value, 2),
        valueCurrency: usd,
        price: trade.input.price ?? null,
        trade: trade.input.kind,
      };
    });
    return {
      account: shareAccount(canonical(balance, 4)),
      totalCount: rows.length,
      matchCount: rows.length,
      offset: query.offset,
      rows: rows.slice(query.offset, query.offset + query.limit),
      balance: canonical(balance, 4),
      cleared: canonical(0n, 4),
      reconciled: canonical(0n, 4),
      ignored: [],
      waiting: 0,
      subaccounts: false,
      with: [],
    };
  }

  function holdings(): HoldingsView {
    const shares = held(trades);
    const lots = workOut(trades).open;
    const cost = lots.reduce((sum, lot) => sum + lot.cost, 0n);
    const value = share(shares, 1_901_000n, 1_000_000n);
    return {
      holdings: [
        {
          account: ref(SHARES),
          security: NWT,
          shares: canonical(shares, 4),
          cost: canonical(cost, 2),
          currency: usd,
          price: {
            id: "p2",
            commodity: NWT,
            currency: usd,
            date: "2026-11-20",
            price: "190.1",
            exact: true,
            source: "file",
          },
          value: canonical(value, 2),
          gain: canonical(value - cost, 2),
          method: method(),
          lots: lots.length,
        },
      ],
      problems: [],
    };
  }

  function settingsAccounts(): AccountInvestingView[] {
    return [
      {
        account: ref(SHARES),
        costBasis: accountMethod,
        tax: "taxable",
        role: "none",
      },
      ...gainsAccounts.map((path) => ({
        account: ref(path),
        costBasis: null,
        tax: "taxable" as const,
        role: "gains" as const,
      })),
    ];
  }

  return {
    accounts: (dollars) => [
      chartAccount("Assets:Brokerage", "asset", dollars, { placeholder: true, hasChildren: true }),
      chartAccount(BROKERAGE_CASH, "asset", dollars, { balance: "7500.00" }),
      shareAccount(canonical(held(trades), 4)),
      chartAccount("Income", "income", dollars, { placeholder: true, hasChildren: true }),
      chartAccount(DIVIDENDS, "income", dollars),
      chartAccount("Equity", "equity", dollars, { placeholder: true, hasChildren: true }),
      chartAccount(OPENING, "equity", dollars),
    ],
    register,
    dispatch(command) {
      switch (command.type) {
        case "enterTrade": {
          const { type: _, ...input } = command;
          const shown = preview(input);
          if (shown.warnings.includes("trade.more_than_held")) {
            throw failure("trade.shares", { held: shown.heldBefore, selling: input.shares ?? "" });
          }
          made += 1;
          const id = `trade-${made}`;
          trades = [...trades, { id, input }];
          return { type: "tradeEntered", id };
        }
        case "editTrade": {
          if (!trades.some((trade) => trade.id === command.id)) {
            throw failure("trade.not_a_trade", { id: command.id });
          }
          preview(command.trade, command.id);
          trades = trades.map((trade) =>
            trade.id === command.id ? { id: trade.id, input: command.trade } : trade,
          );
          return { type: "tradeEdited", id: command.id };
        }
        case "setInvestmentSettings": {
          const { type: _, ...settings } = command;
          bookMethod = settings.costBasis;
          taxRules = settings.taxRules;
          for (const account of settings.accounts) {
            if (account.account === SHARES) {
              accountMethod = account.costBasis ?? null;
            } else if (account.role === "gains") {
              gainsAccounts = [...new Set([...gainsAccounts, account.account])];
            } else {
              gainsAccounts = gainsAccounts.filter((path) => path !== account.account);
            }
          }
          return { type: "investmentSettingsSet", ...settings };
        }
        default:
          return null;
      }
    },
    query(query) {
      switch (query.type) {
        case "tradePreview":
          return { type: "tradePreview", ...preview(query.trade, query.editing) };
        case "tradeDraft": {
          const found = trades.find((trade) => trade.id === query.id);
          if (!found) {
            throw failure("trade.not_a_trade", { id: query.id });
          }
          return { type: "tradeDraft", id: found.id, trade: found.input, edited: false };
        }
        case "holdings":
          return { type: "holdings", ...holdings() };
        case "investmentSettings":
          return {
            type: "investmentSettings",
            costBasis: bookMethod,
            taxRules,
            accounts: settingsAccounts(),
          };
        default:
          return null;
      }
    },
  };
}

function chartAccount(
  path: string,
  kind: AccountView["kind"],
  commodity: CommodityView,
  extra: Partial<AccountView> = {},
): AccountView {
  const names = path.split(":");
  return {
    id: path,
    parentId: names.length > 1 ? names.slice(0, -1).join(":") : null,
    name: names[names.length - 1] ?? path,
    path,
    code: null,
    kind,
    commodity,
    placeholder: false,
    hidden: false,
    depth: names.length - 1,
    hasChildren: false,
    balance: "0.00",
    total: "0.00",
    ...extra,
  };
}

function shareAccount(balance: string): AccountView {
  return chartAccount(SHARES, "asset", NWT, { balance, total: balance });
}
