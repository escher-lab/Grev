// The stand-in engine's trades: a brokerage holding a made-up share, NWT, bought twice, the
// brokerage's cash beside it, and a second made-up share, WGT, that a merger or spin-off can
// bring. Enough to show the share's register, preview and enter a trade of each kind, choose
// lots for a sale, change a trade, mark a transaction typed by hand, and set how cost is
// worked out. Its arithmetic is plain: the oldest lots first, unless lots are chosen; a
// split's fraction sold for cash costs nothing; a transaction typed by hand moves no lots.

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
  InvestmentsQuery,
  InvestmentsView,
  MarkKind,
  Outcome,
  PerformanceView,
  PeriodReturn,
  Query,
  RegisterQuery,
  RegisterRow,
  RegisterView,
  SecurityPageView,
  TaxRules,
  Term,
  TradeInput,
  TradeKind,
  TradePartView,
  TradePreviewView,
  TradeSplitView,
  TransactionView,
} from "../engine";
import { canonical, toMinor } from "../format/entry";

export const NWT: CommodityView = {
  id: "nwt",
  kind: "security",
  code: "NWT",
  name: "Northwind Tools (made up)",
  scale: 4,
};

export const WGT: CommodityView = {
  id: "wgt",
  kind: "security",
  code: "WGT",
  name: "Westgate Rail (made up)",
  scale: 3,
};

/** The accounts the stand-in adds to its chart when it invests. */
export const SHARES = "Assets:Brokerage:Northwind";
export const NEW_SHARES = "Assets:Brokerage:Westgate";
export const BROKERAGE_CASH = "Assets:Brokerage:Cash";
const DIVIDENDS = "Income:Dividends";
const OPENING = "Equity:Opening balances";

/** The spin-off typed by hand, when the stand-in has one. */
export const TYPED = {
  id: "typed-1",
  date: "2026-03-01",
  description: "Westgate spun off from Northwind",
};

export interface FakeTrades {
  /** The accounts to add to the chart. */
  accounts: (usd: CommodityView) => AccountView[];
  register: (query: RegisterQuery) => RegisterView | null;
  /** A transaction of its own, typed by hand, where it has it. */
  transaction: (id: string) => TransactionView | null;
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

/** Shares a trade took from a lot: what they cost and, for some, what they brought. */
interface Part {
  lot: Lot | null;
  shares: bigint;
  cost: bigint;
  proceeds?: bigint;
}

interface Effect {
  shares: bigint;
  value: bigint;
}

function failure(code: string, details: Record<string, string> = {}): ErrorReport {
  return { code, message: code, details };
}

const shares4 = (text: string | undefined) => (text ? (toMinor(text, 4) ?? 0n) : 0n);
const shares3 = (text: string | undefined) => (text ? (toMinor(text, 3) ?? 0n) : 0n);
const cents = (text: string | undefined) => (text ? (toMinor(text, 2) ?? 0n) : 0n);
/** A price or percentage, to six places. */
const fine = (text: string | undefined) => (text ? (toMinor(text, 6) ?? 0n) : 0n);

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
  return share(shares4(input.shares), fine(input.price), 100_000_000n);
}

/** What a plain trade does to the share account: its shares, and its value in dollars. */
function effect(input: TradeInput): Effect {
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

/** A split's new shares for old, as whole numbers above nought. */
function ratioOf(input: TradeInput): [bigint, bigint] {
  const whole = (text: string | undefined) => /^\d+$/.test(text ?? "") && BigInt(text ?? "0") > 0n;
  if (!input.ratioNew || !input.ratioOld) {
    throw failure("trade.needs", { field: "ratio" });
  }
  if (!whole(input.ratioNew) || !whole(input.ratioOld)) {
    throw failure("trade.ratio");
  }
  return [BigInt(input.ratioNew), BigInt(input.ratioOld)];
}

/** Shares of a new security spread over lots by their shares, the last taking what is left. */
function spread(lots: Lot[], received: bigint, held: bigint): bigint[] {
  let given = 0n;
  return lots.map((lot, at) => {
    const part = at + 1 === lots.length ? received - given : (received * lot.shares) / held;
    given += part;
    return part;
  });
}

/** Whether shares acquired on one day and sold on another were held over a year. */
function termOf(acquired: string, sold: string): Term {
  const [year, rest] = [acquired.slice(0, 4), acquired.slice(4)];
  return sold > `${Number(year) + 1}${rest}` ? "long" : "short";
}

export function fakeTrades(usd: CommodityView, options: { typed?: boolean } = {}): FakeTrades {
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
  /** What the spin-off typed by hand is marked as, where there is one. */
  let typedMark: MarkKind | null = options.typed ? "none" : null;

  const commodityOf = (path: string) => (path === SHARES ? NWT : path === NEW_SHARES ? WGT : usd);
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
    commodity: commodityOf(path),
  });
  const method = (): CostBasis => accountMethod ?? bookMethod;
  const ordered = (list: FakeTrade[]) =>
    [...list].sort((a, b) => a.input.date.localeCompare(b.input.date));

  /**
   * The lots after the trades, each trade's effect on the share account, and what one of them
   * took from which lots, or carried to another account.
   */
  function workOut(list: FakeTrade[], watching?: string) {
    const lots: Lot[] = [];
    const effects = new Map<string, Effect>();
    let parts: Part[] = [];
    let carried: { lot: Lot; shares: bigint }[] = [];
    let short = 0n;
    let held = 0n;
    for (const trade of ordered(list)) {
      const { input } = trade;
      const watched = trade.id === watching;
      let change = effect(input);
      if (input.kind === "buy" || input.kind === "opening" || input.kind === "reinvest") {
        lots.push({
          id: `${trade.id}-lot`,
          acquired: input.acquired ?? input.date,
          shares: change.shares,
          cost: change.value,
        });
      } else if (input.kind === "sell" || input.kind === "move") {
        let wanted = shares4(input.shares);
        const taken: Part[] = [];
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
          if (watched) {
            short = wanted;
          }
        }
        if (watched && input.kind === "sell") {
          parts = taken;
        }
        if (watched && input.kind === "move") {
          carried = taken.flatMap((part) =>
            part.lot ? [{ lot: part.lot, shares: part.shares }] : [],
          );
        }
      } else if (input.kind === "split") {
        const [more, fewer] = ratioOf(input);
        const exact = (held * more) / fewer;
        // Cash in lieu pays for what falls short of a whole share.
        const after = input.total ? exact - (exact % 10_000n) : exact;
        const open = lots.filter((lot) => lot.shares > 0n);
        let placed = 0n;
        open.forEach((lot, at) => {
          lot.shares = at + 1 === open.length ? after - placed : (lot.shares * more) / fewer;
          placed += lot.shares;
        });
        change = { shares: after - held, value: -cents(input.total) };
        const newest = open[open.length - 1];
        if (watched && input.total && newest) {
          parts = [{ lot: { ...newest }, shares: 0n, cost: 0n, proceeds: cents(input.total) }];
        }
      } else if (input.kind === "merger" || input.kind === "spin_off") {
        const open = lots.filter((lot) => lot.shares > 0n);
        const received = shares3(input.shares);
        const each = spread(open, received, held);
        const cost = open.reduce((sum, lot) => sum + lot.cost, 0n);
        if (input.kind === "merger") {
          const cash = cents(input.total);
          const worth = input.price ? share(received, fine(input.price), 1_000n * 10_000n) : cost;
          const sold = open.map((lot) => ({
            lot: { ...lot },
            shares: 0n,
            cost: cash > 0n ? share(lot.cost, cash, cash + worth) : 0n,
            proceeds: share(cash, lot.cost, cost),
          }));
          if (watched) {
            carried = open.map((lot, at) => ({
              lot: { ...lot, cost: lot.cost - (sold[at]?.cost ?? 0n) },
              shares: each[at] ?? 0n,
            }));
            parts = cash > 0n ? sold : [];
          }
          for (const lot of open) {
            lot.shares = 0n;
            lot.cost = 0n;
          }
          change = { shares: -held, value: -(worth + cash) };
        } else {
          const percent = fine(input.costShare);
          const passing = open.map((lot) => share(lot.cost, percent, 100_000_000n));
          if (watched) {
            carried = open.map((lot, at) => ({
              lot: { ...lot, cost: passing[at] ?? 0n },
              shares: each[at] ?? 0n,
            }));
          }
          open.forEach((lot, at) => {
            lot.cost -= passing[at] ?? 0n;
          });
          change = { shares: 0n, value: -passing.reduce((sum, part) => sum + part, 0n) };
        }
      }
      held += change.shares;
      effects.set(trade.id, change);
    }
    return { open: lots.filter((lot) => lot.shares > 0n), effects, parts, carried, short, held };
  }

  const held = (list: FakeTrade[]) => workOut(list).held;

  function check(input: TradeInput) {
    if (input.account !== SHARES) {
      throw failure("trade.not_security", { account: input.account });
    }
    const kind = input.kind;
    const needsShares = kind !== "dividend" && kind !== "return_of_capital" && kind !== "split";
    if (kind === "merger" || kind === "spin_off") {
      if (!input.toAccount) {
        throw failure("trade.needs", { field: "to_account" });
      }
      if (input.toAccount !== NEW_SHARES) {
        throw failure("trade.other_security", { account: input.toAccount });
      }
    }
    if (needsShares && !input.shares) {
      throw failure("trade.needs", { field: "shares" });
    }
    if (kind === "split") {
      ratioOf(input);
    }
    const priced = ["buy", "sell", "reinvest", "opening"].includes(kind);
    if (priced && !input.price && !input.total) {
      throw failure("trade.needs", { field: "price" });
    }
    if (kind === "merger" && input.total && !input.price) {
      throw failure("trade.needs", { field: "price" });
    }
    if (kind === "spin_off" && !input.costShare) {
      throw failure("trade.needs", { field: "cost_share" });
    }
    if ((kind === "dividend" || kind === "return_of_capital") && !input.total) {
      throw failure("trade.needs", { field: "total" });
    }
    const paysMoney =
      kind === "split" || kind === "merger"
        ? Boolean(input.total)
        : kind !== "move" && kind !== "reinvest" && kind !== "spin_off";
    if (paysMoney && !input.cash) {
      throw failure("trade.needs", { field: kind === "opening" ? "equity" : "cash" });
    }
    if ((kind === "dividend" || kind === "reinvest") && !input.income) {
      throw failure("trade.needs", { field: "income" });
    }
    if (kind === "move" && !input.toAccount) {
      throw failure("trade.needs", { field: "to_account" });
    }
  }

  function preview(input: TradeInput, editing?: string): TradePreviewView {
    check(input);
    const others = trades.filter((trade) => trade.id !== editing);
    const earlier = others.filter((trade) => trade.input.date <= input.date);
    const before = workOut(earlier);
    const after = workOut([...others, { id: "preview", input }], "preview");
    const { shares, value } = after.effects.get("preview") ?? { shares: 0n, value: 0n };
    const splits: TradeSplitView[] = [
      { account: ref(SHARES), shares: canonical(shares, 4), amount: canonical(value, 2) },
    ];
    const money = (path: string | undefined, amount: bigint) =>
      splits.push({ account: ref(path ?? ""), shares: null, amount: canonical(amount, 2) });
    const kind = input.kind;
    if (kind === "dividend") {
      money(input.cash, cents(input.total));
      money(input.income, -cents(input.total));
    } else if (kind === "reinvest") {
      money(input.income, -value);
    } else if (kind === "move") {
      splits.push({
        account: ref(input.toAccount ?? ""),
        shares: canonical(-shares, 4),
        amount: canonical(0n, 2),
      });
    } else if (kind === "merger" || kind === "spin_off") {
      const cash = kind === "merger" ? cents(input.total) : 0n;
      splits.push({
        account: ref(NEW_SHARES),
        shares: canonical(shares3(input.shares), 3),
        amount: canonical(-value - cash, 2),
      });
      if (cash > 0n) {
        money(input.cash, cash);
      }
    } else if (kind === "split") {
      if (input.total) {
        money(input.cash, cents(input.total));
      }
    } else {
      money(input.cash, -value);
    }
    const sale = kind === "sell" || after.parts.length > 0;
    const proceeds =
      kind === "sell" ? -value : after.parts.reduce((sum, part) => sum + (part.proceeds ?? 0n), 0n);
    const parts: TradePartView[] = [];
    let given = 0n;
    after.parts.forEach((part, at) => {
      const brought =
        part.proceeds ??
        (at + 1 === after.parts.length ? proceeds - given : share(proceeds, part.shares, -shares));
      given += brought;
      parts.push({
        lot: part.lot?.id ?? null,
        acquired: part.lot?.acquired ?? null,
        shares: canonical(part.shares, 4),
        cost: canonical(part.cost, 2),
        proceeds: canonical(brought, 2),
        gain: canonical(brought - part.cost, 2),
        term: taxRules === "us" && part.lot ? termOf(part.lot.acquired, input.date) : null,
      });
    });
    const into = kind === "move" ? NWT : kind === "merger" || kind === "spin_off" ? WGT : null;
    const carried: TradePartView[] = after.carried.map(({ lot, shares: count }) => ({
      lot: lot.id,
      acquired: lot.acquired,
      shares: canonical(count, into?.scale ?? 4),
      cost: canonical(lot.cost, 2),
      proceeds: null,
      gain: null,
      term: null,
    }));
    const cost = after.parts.reduce((sum, part) => sum + part.cost, 0n);
    const warnings: string[] = [];
    const chosen = input.lots.reduce((sum, choice) => sum + shares4(choice.shares), 0n);
    if (chosen > -shares && input.lots.length > 0) {
      warnings.push("trade.lots_too_many");
    }
    if (after.short > 0n) {
      warnings.push("trade.more_than_held");
    }
    return {
      description: input.description ?? "",
      currency: usd,
      security: NWT,
      splits,
      parts,
      carried,
      into,
      proceeds: sale ? canonical(proceeds, 2) : null,
      cost: sale ? canonical(cost, 2) : null,
      gain: sale ? canonical(proceeds - cost, 2) : null,
      heldBefore: canonical(before.held, 4),
      heldAfter: canonical(before.held + shares, 4),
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

  /** The spin-off typed by hand, as the engine shows a transaction. */
  function typedView(): TransactionView | null {
    if (typedMark === null) {
      return null;
    }
    const split = (id: string, path: string, quantity: string, value: string) => ({
      id,
      accountId: path,
      accountPath: path,
      commodity: commodityOf(path),
      quantity,
      value,
      memo: "",
      action: "",
      state: "unreconciled" as const,
    });
    return {
      id: TYPED.id,
      date: TYPED.date,
      number: null,
      description: TYPED.description,
      notes: "",
      currency: usd,
      enteredAt: "2026-03-01T10:00:00Z",
      simple: false,
      splits: [
        split(`${TYPED.id}-1`, SHARES, "0.0000", "-250.00"),
        split(`${TYPED.id}-2`, NEW_SHARES, "6.000", "250.00"),
      ],
      documents: [],
      trade: typedMark === "none" ? null : typedMark,
      marked: typedMark !== "none",
      held: null,
      contact: null,
    };
  }

  /** The second share's register: the shares a merger or spin-off brought into it. */
  function newSharesRegister(query: RegisterQuery): RegisterView {
    let balance = 0n;
    const rows: RegisterRow[] = ordered(trades)
      .filter(
        (trade) =>
          (trade.input.kind === "merger" || trade.input.kind === "spin_off") &&
          trade.input.toAccount === NEW_SHARES,
      )
      .map((trade, index) => {
        const shares = shares3(trade.input.shares);
        balance += shares;
        return {
          transactionId: trade.id,
          index,
          date: trade.input.date,
          number: null,
          description: trade.input.description ?? "",
          memo: "",
          amount: canonical(shares, 3),
          balance: canonical(balance, 3),
          state: "unreconciled",
          other: { type: "account", id: SHARES, path: SHARES },
          simple: false,
          documents: 0,
          account: null,
          commodity: null,
          value: null,
          valueCurrency: usd,
          price: trade.input.price ?? null,
          trade: trade.input.kind,
          marked: false,
          converted: null,
          held: null,
          contact: null,
          contactName: "",
          open: null,
        };
      });
    const held = canonical(balance, 3);
    return {
      account: chartAccount(NEW_SHARES, "asset", WGT, { balance: held, total: held }),
      totalCount: rows.length,
      matchCount: rows.length,
      offset: query.offset,
      rows: rows.slice(query.offset, query.offset + query.limit),
      balance: held,
      cleared: canonical(0n, 3),
      reconciled: canonical(0n, 3),
      ignored: [],
      waiting: 0,
      subaccounts: false,
      with: [],
      converted: null,
      business: false,
    };
  }

  function register(query: RegisterQuery): RegisterView | null {
    if (query.account === NEW_SHARES) {
      return newSharesRegister(query);
    }
    if (query.account !== SHARES) {
      return null;
    }
    const { effects } = workOut(trades);
    const entries: {
      id: string;
      date: string;
      description: string;
      memo: string;
      change: Effect;
      other: string;
      price: string | null;
      trade: TradeKind | null;
      marked: boolean;
    }[] = ordered(trades).map((trade) => {
      const change = effects.get(trade.id) ?? { shares: 0n, value: 0n };
      return {
        id: trade.id,
        date: trade.input.date,
        description: trade.input.description ?? "",
        memo: trade.input.memo ?? "",
        change,
        other: trade.input.cash ?? trade.input.toAccount ?? DIVIDENDS,
        price: trade.input.price ?? null,
        trade: trade.input.kind,
        marked: false,
      };
    });
    const typed = typedView();
    if (typed) {
      entries.push({
        id: typed.id,
        date: typed.date,
        description: typed.description,
        memo: "",
        change: { shares: 0n, value: -25_000n },
        other: NEW_SHARES,
        price: null,
        trade: typed.trade,
        marked: typed.marked,
      });
      entries.sort((a, b) => a.date.localeCompare(b.date));
    }
    let balance = 0n;
    const rows: RegisterRow[] = entries.map((entry, index) => {
      balance += entry.change.shares;
      return {
        transactionId: entry.id,
        index,
        date: entry.date,
        number: null,
        description: entry.description,
        memo: entry.memo,
        amount: canonical(entry.change.shares, 4),
        balance: canonical(balance, 4),
        state: "unreconciled",
        other: { type: "account", id: entry.other, path: entry.other },
        simple: false,
        documents: 0,
        account: null,
        commodity: null,
        value: canonical(entry.change.value, 2),
        valueCurrency: usd,
        price: entry.price,
        trade: entry.trade,
        marked: entry.marked,
        converted: null,
        held: null,
        contact: null,
        contactName: "",
        open: null,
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
      converted: null,
      business: false,
    };
  }

  function holdings(): HoldingsView {
    const worked = workOut(trades);
    const shares = worked.held;
    const lots = worked.open;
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

  /** The holding's figures at the made-up latest price, 190.1. */
  function figures() {
    const worked = workOut(trades);
    const shares = worked.held;
    const cost = worked.open.reduce((sum, lot) => sum + lot.cost, 0n);
    const value = share(shares, 1_901_000n, 1_000_000n);
    const percent = (part: bigint, whole: bigint) =>
      whole === 0n ? null : canonical(share(part, 1000n, whole), 1);
    return { worked, shares, cost, value, percent };
  }

  const latest = {
    id: "p2",
    commodity: NWT,
    currency: usd,
    date: "2026-11-20",
    price: "190.1",
    exact: true,
    source: "file" as const,
  };

  /** Returns as the stand-in has them: made up, not worked out. */
  function returns(to: string, end: string, moneyIn: string): PeriodReturn[] {
    return [
      {
        period: "year",
        from: "2026-01-05",
        to,
        timeWeighted: "12.3",
        timeWeightedPerYear: null,
        moneyWeighted: "-4.5",
        moneyWeightedPerYear: null,
        startValue: "0.00",
        endValue: end,
        moneyIn,
        moneyOut: "0.00",
      },
      {
        period: "all",
        from: "2026-01-05",
        to,
        timeWeighted: "12.3",
        timeWeightedPerYear: null,
        moneyWeighted: "-4.5",
        moneyWeightedPerYear: null,
        startValue: "0.00",
        endValue: end,
        moneyIn,
        moneyOut: "0.00",
      },
    ];
  }

  function investments(query: InvestmentsQuery): InvestmentsView {
    const { shares, cost, value, percent } = figures();
    const money = (amount: bigint) => canonical(amount, 2);
    const held = shares !== 0n || query.showSold;
    return {
      asOf: query.asOf ?? "2026-11-25",
      currency: usd,
      yearBegan: "2026-01-01",
      tiles: {
        value: money(value),
        valueBefore: "0.00",
        cost: money(cost),
        unrealized: money(value - cost),
        realized: "0.00",
        income: "0.00",
        timeWeighted: "12.3",
        moneyWeighted: "-4.5",
      },
      groups: held
        ? [
            {
              account: ref("Assets:Brokerage"),
              cash: null,
              rows: [
                {
                  account: ref(SHARES),
                  security: NWT,
                  shares: canonical(shares, 4),
                  price: latest,
                  priceStatus: "old",
                  currency: usd,
                  value: money(value),
                  cost: money(cost),
                  gain: money(value - cost),
                  gainPercent: percent(value - cost, cost),
                  share: "100.0",
                },
              ],
              value: money(value),
              cost: money(cost),
              gain: money(value - cost),
            },
          ]
        : [],
      total: {
        value: money(value),
        cost: money(cost),
        gain: money(value - cost),
        gainPercent: percent(value - cost, cost),
      },
      attention: [
        {
          code: "price.old",
          security: NWT,
          account: ref(SHARES),
          date: "2026-11-20",
          count: 0,
          posted: null,
          worked: null,
          currency: null,
          transaction: null,
        },
      ],
      leftOut: [],
    };
  }

  function securityPage(): SecurityPageView {
    const { worked, shares, cost, value } = figures();
    const money = (amount: bigint) => canonical(amount, 2);
    return {
      security: {
        commodity: NWT,
        exchange: "NYSE",
        identifier: "",
        quoteSymbol: "",
        quoteCurrency: "",
        fetch: false,
        accounts: [ref(SHARES)],
        latest,
        prices: 3,
        deletable: false,
      },
      asOf: "2026-11-25",
      currency: usd,
      shares: canonical(shares, 4),
      price: latest,
      value: money(value),
      cost: money(cost),
      unrealized: money(value - cost),
      realized: "0.00",
      income: "0.00",
      returns: returns("2026-11-25", money(value), money(cost)),
      prices: [
        { date: "2026-01-05", price: "100" },
        { date: "2026-02-05", price: "150" },
        { date: "2026-11-20", price: "190.1" },
      ],
      lots: worked.open.map((lot) => {
        const worth = share(lot.shares, 1_901_000n, 1_000_000n);
        return {
          lot: lot.id,
          account: ref(SHARES),
          acquired: lot.acquired,
          shares: canonical(lot.shares, 4),
          cost: money(lot.cost),
          currency: usd,
          costPerShare: null,
          value: money(worth),
          gain: money(worth - lot.cost),
          term: taxRules === "us" ? ("short" as const) : null,
        };
      }),
      sales: [],
      trades: ordered(trades)
        .reverse()
        .map((trade) => ({
          transaction: trade.id,
          date: trade.input.date,
          account: ref(SHARES),
          kind: trade.input.kind,
          description: trade.input.description ?? "",
          shares: canonical(effect(trade.input).shares, 4),
          value: canonical(effect(trade.input).value, 2),
          income: null,
          currency: usd,
        })),
      tradeCount: trades.length,
      accounts: settingsAccounts().filter((setting) => setting.account.id === SHARES),
    };
  }

  function performance(): PerformanceView {
    const { cost, value } = figures();
    return {
      asOf: "2026-11-25",
      currency: usd,
      periods: returns("2026-11-25", canonical(value, 2), canonical(cost, 2)),
      leftOut: [],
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
      chartAccount(NEW_SHARES, "asset", WGT, {
        balance: typedMark === null ? "0.000" : "6.000",
        total: typedMark === null ? "0.000" : "6.000",
      }),
      chartAccount("Income", "income", dollars, { placeholder: true, hasChildren: true }),
      chartAccount(DIVIDENDS, "income", dollars),
      chartAccount("Equity", "equity", dollars, { placeholder: true, hasChildren: true }),
      chartAccount(OPENING, "equity", dollars),
    ],
    register,
    transaction: (id) => (id === TYPED.id ? typedView() : null),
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
        case "markTrade": {
          const entered = trades.find((trade) => trade.id === command.id);
          if (entered) {
            throw failure("trade.mark_kept", { kind: entered.input.kind });
          }
          if (command.id !== TYPED.id || typedMark === null) {
            return null;
          }
          // It moves cost from one share to new shares of another: a spin-off, nothing else.
          if (command.kind !== "spin_off" && command.kind !== "none") {
            throw failure("trade.mark_shape", { kind: command.kind });
          }
          typedMark = command.kind;
          return { type: "tradeMarked", id: command.id };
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
        case "investments":
          return { type: "investments", ...investments(query) };
        case "securityPage":
          if (query.security !== NWT.id && query.security !== NWT.code) {
            throw failure("security.not_found", { reference: query.security });
          }
          return { type: "securityPage", ...securityPage() };
        case "performance":
          return { type: "performance", ...performance() };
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
    listed: true,
    worth: null,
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
