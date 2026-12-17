// The stand-in engine's inbox: four lines from one statement for Checking, a saved CSV
// layout and two rules. Proposals are fixed rather than worked out; what the tests look at
// is what the interface shows of them and what it sends back.

import type {
  AccountRef,
  Answer,
  Command,
  CsvLayoutView,
  InboxLineView,
  InboxRow,
  InboxView,
  LineState,
  Outcome,
  Proposal,
  ProposalLevel,
  Query,
  RuleView,
  SavedLayoutView,
  StatementFile,
  StatementPreview,
  StatementReading,
  StatementToReconcile,
  StatementView,
} from "../engine";

interface FakeLine {
  id: string;
  account: string;
  date: string;
  payee: string;
  memo: string;
  amount: string;
  state: LineState;
  level: ProposalLevel;
  proposal: Proposal;
}

interface FakeRule {
  id: string;
  name: string;
  condition: string;
  fromAccount: string | null;
  account: string;
  description: string | null;
  enabled: boolean;
}

/** The layout a CSV file of three columns is read with: date, description, amount. */
export const CSV_LAYOUT: CsvLayoutView = {
  version: 1,
  encoding: "",
  delimiter: ",",
  skip: 0,
  header: true,
  date: 0,
  dateOrder: "ymd",
  amount: { type: "signed", column: 2 },
  decimal: "point",
  negate: false,
  payee: [1],
  memo: [],
  number: null,
  reference: null,
  balance: null,
};

export interface FakeInbox {
  /** What a command does to the inbox, or null for a command that is not about it. */
  dispatch: (command: Command) => Outcome["result"] | null;
  /** The answer to a query about the inbox, or null for one that is not about it. */
  query: (query: Query) => Answer | null;
  /** How many lines wait, in one account or all. */
  waiting: (account?: string) => number;
  /** The statement for Checking, as one to reconcile against. */
  toReconcile: () => StatementToReconcile;
}

export function fakeInbox(
  refOf: (path: string) => AccountRef,
  /** Whether a reconciliation was done against the statement. */
  isReconciled: (statement: string) => boolean,
  options: {
    /** Whether a fifth line is the bakery paying INV-2027-0001, proposed as its payment. */
    payment?: boolean;
    /** The receivable account in euros, where a line in the euro account is the bakery paying
     * INV-2026-0008, proposed as its payment. */
    abroad?: AccountRef;
    /** The same account, where a line in the euro account pays the bakery back what is left of
     * its payment of 2027-01-11, which has no number. */
    paidBack?: AccountRef;
  } = {},
): FakeInbox {
  const ruled = (account: string, rule: string): Proposal => ({
    type: "account",
    account: refOf(account),
    source: "rule",
    confidence: 100,
    rule,
    examples: 0,
  });
  let lines: FakeLine[] = [
    {
      id: "l1",
      account: "Assets:Checking",
      date: "2026-11-14",
      payee: "WEEKLY SHOP",
      memo: "",
      amount: "-54.20",
      state: "waiting",
      level: "ready",
      proposal: {
        type: "match",
        transactionId: "t2",
        date: "2026-11-14",
        description: "Weekly shop",
        confidence: 92,
      },
    },
    {
      id: "l2",
      account: "Assets:Checking",
      date: "2026-11-16",
      payee: "CORNER GROCER 1234",
      memo: "Card payment",
      amount: "-23.40",
      state: "waiting",
      level: "ready",
      proposal: ruled("Expenses:Groceries", "Corner grocer"),
    },
    {
      id: "l3",
      account: "Assets:Checking",
      date: "2026-11-17",
      payee: "Bistro Nord",
      memo: "",
      amount: "-45.00",
      state: "waiting",
      level: "check",
      proposal: {
        type: "account",
        account: refOf("Expenses:Dining out"),
        source: "learned",
        confidence: 62,
        rule: null,
        examples: 3,
      },
    },
    {
      id: "l4",
      account: "Assets:Checking",
      date: "2026-11-18",
      payee: "ACME PAYROLL",
      memo: "Salary",
      amount: "2500.00",
      state: "waiting",
      level: "choose",
      proposal: { type: "nothing" },
    },
    ...(options.payment
      ? [
          {
            id: "l5",
            account: "Assets:Checking",
            date: "2027-01-14",
            payee: "HARBOR LANE BAKERY",
            memo: "INV-2027-0001",
            amount: "850.00",
            state: "waiting",
            level: "ready",
            proposal: {
              type: "payment",
              contact: "contact-bakery",
              contactName: "Harbor Lane Bakery (made up)",
              kind: "received",
              account: {
                id: "acc-receivable",
                path: "Assets:Accounts receivable",
                kind: "asset",
                commodity: refOf("Assets:Checking").commodity,
              },
              items: [
                {
                  transaction: "txn-doc-january",
                  invoice: "doc-january",
                  kind: "invoice",
                  number: "INV-2027-0001",
                  date: "2027-01-05",
                  amount: "850.00",
                  discount: "",
                },
              ],
              onAccount: "0.00",
              confidence: 90,
            },
          } satisfies FakeLine,
        ]
      : []),
    ...(options.abroad
      ? [
          {
            id: "l6",
            account: "Assets:Euro account",
            date: "2027-01-14",
            payee: "HARBOR LANE ABROAD",
            memo: "INV-2026-0008",
            amount: "500.00",
            state: "waiting",
            level: "ready",
            proposal: {
              type: "payment",
              contact: "contact-bakery",
              contactName: "Harbor Lane Bakery (made up)",
              kind: "received",
              account: options.abroad,
              items: [
                {
                  transaction: "txn-doc-abroad",
                  invoice: "doc-abroad",
                  kind: "invoice",
                  number: "INV-2026-0008",
                  date: "2026-11-20",
                  amount: "500.00",
                  discount: "",
                },
              ],
              onAccount: "0.00",
              confidence: 90,
            },
          } satisfies FakeLine,
        ]
      : []),
    ...(options.paidBack
      ? [
          {
            id: "l7",
            account: "Assets:Euro account",
            date: "2027-01-14",
            payee: "BAKERY PAID BACK",
            memo: "",
            amount: "-20.00",
            state: "waiting",
            level: "check",
            proposal: {
              type: "payment",
              contact: "contact-bakery",
              contactName: "Harbor Lane Bakery (made up)",
              kind: "refund_to_them",
              account: options.paidBack,
              items: [
                {
                  transaction: "txn-pay-abroad",
                  invoice: null,
                  kind: "payment",
                  number: "",
                  date: "2027-01-11",
                  amount: "20.00",
                  discount: "",
                },
              ],
              onAccount: "0.00",
              confidence: 60,
            },
          } satisfies FakeLine,
        ]
      : []),
  ];
  let rules: FakeRule[] = [
    {
      id: "r1",
      name: "Corner grocer",
      condition: "corner grocer",
      fromAccount: "Assets:Checking",
      account: "Expenses:Groceries",
      description: "Corner grocer",
      enabled: true,
    },
    {
      id: "r2",
      name: "",
      condition: "coffee",
      fromAccount: null,
      account: "Expenses:Dining out",
      description: null,
      enabled: false,
    },
  ];
  let layouts: SavedLayoutView[] = [
    {
      id: "layout-1",
      name: "Big Bank",
      columns: ["date", "description", "amount"],
      layout: CSV_LAYOUT,
      used: 1,
    },
  ];
  let imported = 0;
  let made = 0;

  const statement = (): StatementView => {
    const count = (state: LineState) =>
      lines.filter((line) => line.id.startsWith("l") && line.state === state).length;
    return {
      id: "s1",
      account: refOf("Assets:Checking"),
      format: "ofx",
      fileName: "checking.ofx",
      startsOn: "2026-11-14",
      endsOn: "2026-11-18",
      opening: "1634.20",
      closing: "1500.00",
      closingDate: "2026-11-18",
      importedAt: "2026-11-18T09:00:00Z",
      waiting: count("waiting"),
      entered: count("entered"),
      matched: count("matched"),
      dismissed: count("dismissed"),
      balanceCheck: { book: "1554.20", agrees: false },
      reconciled: isReconciled("s1"),
      reconcilable: !isReconciled("s1"),
      document: null,
    };
  };

  const toReconcile = (): StatementToReconcile => ({
    id: "s1",
    account: refOf("Assets:Checking"),
    fileName: "checking.ofx",
    closing: "1500.00",
    date: "2026-11-18",
  });

  const words = (filter: string) =>
    filter
      .toLowerCase()
      .split(/\s+/)
      .filter((word) => word !== "");
  const matches = (line: FakeLine, filter: string) => {
    const text = `${line.payee} ${line.memo}`.toLowerCase();
    return words(filter).every((word) => text.includes(word));
  };

  const rowOf = (line: FakeLine, index: number): InboxRow => ({
    lineId: line.id,
    index,
    account: refOf(line.account),
    date: line.date,
    payee: line.payee,
    memo: line.memo,
    number: null,
    amount: line.amount,
    description: line.payee,
    state: line.state,
    level: line.level,
    proposal: line.proposal,
  });

  function inbox(query: Extract<Query, { type: "inbox" }>): InboxView {
    const here = lines.filter((line) => !query.account || line.account === query.account);
    const waiting = here.filter((line) => line.state === "waiting");
    const shown = (
      query.show === "dismissed"
        ? here.filter((line) => line.state === "dismissed")
        : waiting.filter((line) => {
            switch (query.show) {
              case "all":
                return true;
              case "duplicates":
                return line.level === "duplicate";
              default:
                return line.level === query.show;
            }
          })
    ).filter((line) => matches(line, query.filter));
    const kept = shown.map(rowOf);
    const level = (wanted: ProposalLevel) => waiting.filter((line) => line.level === wanted).length;
    const byAccount = new Map<string, number>();
    for (const line of lines.filter((candidate) => candidate.state === "waiting")) {
      byAccount.set(line.account, (byAccount.get(line.account) ?? 0) + 1);
    }
    return {
      totalCount: waiting.length,
      matchCount: kept.length,
      offset: query.offset,
      rows: kept.slice(query.offset, query.offset + query.limit),
      ready: level("ready"),
      check: level("check"),
      choose: level("choose"),
      duplicates: level("duplicate"),
      dismissed: here.filter((line) => line.state === "dismissed").length,
      accounts: [...byAccount].map(([account, count]) => ({
        account: refOf(account),
        waiting: count,
      })),
      ignored: [],
      // Once every line of the statement is dealt with, it is offered for reconciling.
      reconcile:
        !isReconciled("s1") &&
        !lines.some((candidate) => candidate.id.startsWith("l") && candidate.state === "waiting") &&
        (!query.account || query.account === "Assets:Checking")
          ? [toReconcile()]
          : [],
    };
  }

  function line(id: string): FakeLine {
    const found = lines.find((candidate) => candidate.id === id);
    if (!found) {
      throw { code: "inbox.line_not_found", message: `there is no line ${id}`, details: { id } };
    }
    return found;
  }

  function details(found: FakeLine): InboxLineView {
    const proposal = found.proposal;
    return {
      row: rowOf(found, 0),
      bankId: `FIT-${found.id}`,
      kind: found.amount.startsWith("-") ? "DEBIT" : "CREDIT",
      valueDate: null,
      hint: null,
      statementId: "s1",
      fileName: "checking.ofx",
      importedAt: "2026-11-18T09:00:00Z",
      account: proposal.type === "account" ? proposal : null,
      candidates: proposal.type === "match" ? [proposal] : [],
      examples:
        proposal.type === "account" && proposal.source === "learned"
          ? [
              {
                description: "Bistro Nord",
                account: proposal.account,
                count: proposal.examples,
                date: "2026-10-30",
              },
            ]
          : [],
    };
  }

  function preview(
    file: StatementFile,
    reading: StatementReading,
    account: string | undefined,
  ): StatementPreview {
    const csv = file.fileName.toLowerCase().endsWith(".csv");
    const layout = reading.layout ?? CSV_LAYOUT;
    const complete = layout.date !== null && layout.amount.type !== "missing";
    return {
      format: csv ? "csv" : "ofx",
      bankAccount: csv ? null : "123456789",
      currency: "USD",
      startsOn: "2026-11-14",
      endsOn: "2026-11-19",
      opening: null,
      closing: csv ? null : { amount: "3989.40", date: "2026-11-19" },
      // An OFX file names the bank account, and the book remembers where it went before.
      account: account ? refOf(account) : csv ? null : refOf("Assets:Checking"),
      lines: [
        {
          entry: 1,
          date: "2026-11-14",
          payee: "WEEKLY SHOP",
          // A CSV file of the bank's has no memo column.
          memo: csv ? "" : "Card payment",
          amount: "-54.20",
          status: "already_imported",
        },
        {
          entry: 2,
          date: "2026-11-19",
          payee: "HARDWARE STORE",
          memo: "",
          amount: "-22.20",
          status: "new",
        },
      ],
      newLines: complete ? 1 : 0,
      alreadyImported: 1,
      unreadable: 0,
      problems: [],
      notes: [],
      parts: [],
      dateOrder: csv ? { order: layout.dateOrder, certain: true } : null,
      csv: csv
        ? {
            layout,
            complete,
            header: ["Date", "Description", "Amount"],
            rows: [
              ["2026-11-14", "WEEKLY SHOP", "-54.20"],
              ["2026-11-19", "HARDWARE STORE", "-22.20"],
            ],
            columns: 3,
            total: 2,
            signature: "date\u001fdescription\u001famount",
            saved: null,
          }
        : null,
      importedBefore: null,
      currencyMismatch: null,
    };
  }

  const ruleView = (rule: FakeRule, position: number): RuleView => ({
    id: rule.id,
    position,
    name: rule.name,
    condition: rule.condition,
    fromAccount: rule.fromAccount ? refOf(rule.fromAccount) : null,
    account: refOf(rule.account),
    description: rule.description,
    enabled: rule.enabled,
    waiting: lines.filter(
      (candidate) => candidate.state === "waiting" && matches(candidate, rule.condition),
    ).length,
  });

  const settle = (ids: string[], from: LineState, to: LineState) => {
    let count = 0;
    lines = lines.map((candidate) => {
      if (ids.includes(candidate.id) && candidate.state === from) {
        count += 1;
        return { ...candidate, state: to };
      }
      return candidate;
    });
    return count;
  };

  return {
    toReconcile,
    waiting: (account) =>
      lines.filter(
        (candidate) => candidate.state === "waiting" && (!account || candidate.account === account),
      ).length,

    dispatch(command) {
      switch (command.type) {
        case "enterLines": {
          const ready = command.ready
            ? lines
                .filter(
                  (candidate) =>
                    candidate.state === "waiting" &&
                    candidate.level === "ready" &&
                    (!command.account || candidate.account === command.account),
                )
                .map((candidate) => candidate.id)
            : [];
          const chosen = [...new Set([...command.lines, ...ready])];
          for (const id of chosen) {
            if (line(id).proposal.type === "nothing") {
              throw {
                code: "inbox.needs_account",
                message: "the line needs an account",
                details: { payee: line(id).payee },
              };
            }
          }
          const matched = chosen.filter((id) => line(id).proposal.type === "match");
          const count =
            settle(matched, "waiting", "matched") +
            settle(
              chosen.filter((id) => !matched.includes(id)),
              "waiting",
              "entered",
            );
          return { type: "linesEntered", count };
        }
        case "dismissLines":
          return { type: "linesDismissed", count: settle(command.lines, "waiting", "dismissed") };
        case "restoreLines":
          return { type: "linesRestored", count: settle(command.lines, "dismissed", "waiting") };
        case "chooseForLine": {
          const chosen = command.account;
          lines = lines.map((candidate) =>
            candidate.id === command.line && chosen
              ? {
                  ...candidate,
                  level: "ready",
                  proposal: {
                    type: "account",
                    account: refOf(chosen),
                    source: "chosen",
                    confidence: 100,
                    rule: null,
                    examples: 0,
                  },
                }
              : candidate,
          );
          return { type: "lineChosen", id: command.line };
        }
        case "matchLine":
          settle([command.line], "waiting", "matched");
          return { type: "lineMatched", id: command.line };
        case "importStatement": {
          imported += 1;
          lines = [
            ...lines,
            {
              id: `new-${imported}`,
              account: command.account,
              date: "2026-11-19",
              payee: "HARDWARE STORE",
              memo: "",
              amount: "-22.20",
              state: "waiting",
              level: "choose",
              proposal: { type: "nothing" },
            },
          ];
          return {
            type: "statementImported",
            kept: false,
            id: `s-${imported}`,
            added: 1,
            alreadyImported: 1,
            unreadable: 0,
          };
        }
        case "saveCsvLayout": {
          const id = command.id ?? `layout-new-${layouts.length + 1}`;
          const saved: SavedLayoutView = {
            id,
            name: command.name,
            columns: command.signature === "" ? [] : command.signature.split("\u001f"),
            layout: command.layout,
            used: layouts.find((layout) => layout.id === id)?.used ?? 0,
          };
          layouts = command.id
            ? layouts.map((layout) => (layout.id === id ? saved : layout))
            : [...layouts, saved];
          return { type: "layoutSaved", id };
        }
        case "deleteCsvLayout":
          layouts = layouts.filter((layout) => layout.id !== command.id);
          return { type: "layoutDeleted", id: command.id };
        case "createRule": {
          made += 1;
          const id = `rule-${made}`;
          rules = [
            ...rules,
            {
              id,
              name: command.name,
              condition: command.condition,
              fromAccount: command.fromAccount ?? null,
              account: command.account,
              description: command.description ?? null,
              enabled: command.enabled,
            },
          ];
          return { type: "ruleCreated", id };
        }
        case "editRule":
          rules = rules.map((rule) =>
            rule.id === command.id
              ? {
                  id: rule.id,
                  name: command.rule.name,
                  condition: command.rule.condition,
                  fromAccount: command.rule.fromAccount ?? null,
                  account: command.rule.account,
                  description: command.rule.description ?? null,
                  enabled: command.rule.enabled,
                }
              : rule,
          );
          return { type: "ruleEdited", id: command.id };
        case "moveRule": {
          const moving = rules.find((rule) => rule.id === command.id);
          if (moving) {
            const rest = rules.filter((rule) => rule.id !== command.id);
            rest.splice(command.position, 0, moving);
            rules = rest;
          }
          return { type: "ruleMoved", id: command.id };
        }
        case "deleteRule":
          rules = rules.filter((rule) => rule.id !== command.id);
          return { type: "ruleDeleted", id: command.id };
        default:
          return null;
      }
    },

    query(query) {
      switch (query.type) {
        case "inbox":
          return { type: "inbox", ...inbox(query) };
        case "inboxLine":
          return { type: "inboxLine", ...details(line(query.id)) };
        case "statements":
          return { type: "statements", statements: [statement()], layouts };
        case "rules":
          return { type: "rules", rules: rules.map(ruleView) };
        case "testRule": {
          const waiting = lines.filter(
            (candidate) => candidate.state === "waiting" && matches(candidate, query.condition),
          );
          return {
            type: "testRule",
            waiting: waiting.length,
            earlier: waiting.length * 3,
            examples: waiting.map((candidate) => candidate.payee).slice(0, 3),
            ignored: [],
          };
        }
        case "previewStatement":
          return {
            type: "previewStatement",
            ...preview(query.file, query.reading, query.account),
          };
        default:
          return null;
      }
    },
  };
}
