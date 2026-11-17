// Generated from the Rust types in crates/books-app/src/api.rs. Do not edit by hand.
// To regenerate: cargo run -p books-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts

export type Command = { "type": "createAccount" } & CreateAccount | { "type": "postTransaction" } & PostTransaction | { "type": "editTransaction" } & EditTransaction | { "type": "deleteTransaction" } & DeleteTransaction | { "type": "setCleared" } & SetCleared | { "type": "undo" } | { "type": "redo" };

export type CreateAccount = { name: string, 
/**
 * The parent account, by id or by path. Leave out for an account at the top level.
 */
parent?: string, 
/**
 * Leave out to take the parent's kind. A top-level account must say.
 */
kind?: AccountKind, 
/**
 * The code of the commodity the account holds, such as `EUR`. Leave out to take the
 * parent's commodity or, at the top level, the book's base currency.
 */
commodity?: string, 
/**
 * A reference number, as in a numbered chart of accounts.
 */
code?: string, 
/**
 * A placeholder groups other accounts and cannot be posted to.
 */
placeholder: boolean, };

export type PostTransaction = { 
/**
 * The posting date, as `YYYY-MM-DD`.
 */
date: string, description: string, 
/**
 * A cheque number or other short reference.
 */
number?: string, 
/**
 * The code of the currency the transaction balances in. Leave out for the book's
 * base currency.
 */
currency?: string, notes?: string, splits: Array<NewSplit>, };

export type NewSplit = { 
/**
 * In an edit, the id of the split this replaces. Leave out for a new split.
 */
id?: string, 
/**
 * The account, by id or by path. A path may be shortened to its last part or parts
 * when that still names exactly one account: `Groceries` for `Expenses:Groceries`.
 */
account: string, 
/**
 * How much of the account's own commodity. Positive is a debit, negative a credit.
 */
quantity: string, 
/**
 * What that quantity is worth in the transaction's currency. Leave out when the
 * account holds that currency, where the two are the same figure.
 */
value?: string, memo?: string, 
/**
 * A short label such as Buy, Sell or Interest.
 */
action?: string, };

export type EditTransaction = { id: string, 
/**
 * The posting date, as `YYYY-MM-DD`.
 */
date: string, description: string, number?: string, notes?: string, currency?: string, splits: Array<NewSplit>, 
/**
 * A split that has been reconciled may only be changed or removed when this is set.
 * Without it, the edit is refused with `transaction.reconciled`, so that the person
 * can be asked first.
 */
confirmReconciled: boolean, };

export type DeleteTransaction = { id: string, 
/**
 * As for an edit: needed to delete a transaction with a reconciled split.
 */
confirmReconciled: boolean, };

export type SetCleared = { transaction: string, 
/**
 * The account whose splits change, by id or by path.
 */
account: string, cleared: boolean, };

export type Outcome = { result: CommandResult, 
/**
 * The change set that recorded the command, or `null` if it altered nothing.
 */
changeSet: ChangeSetView | null, 
/**
 * The tables the command altered. A screen showing any of them should ask again.
 */
touched: Array<string>, 
/**
 * What Undo and Redo would do now.
 */
undo: UndoState, };

export type BookChanged = { changeSet: ChangeSetView, 
/**
 * The tables that were altered.
 */
touched: Array<string>, undo: UndoState, };

export type CommandResult = { "type": "accountCreated" } & Created | { "type": "transactionPosted" } & Created | { "type": "transactionEdited" } & Created | { "type": "transactionDeleted" } & Created | { "type": "clearedChanged" } & Created | { "type": "undone" } & Reversible | { "type": "redone" } & Reversible | { "type": "nothingToUndo" } | { "type": "nothingToRedo" };

export type Created = { id: string, };

export type Reversible = { 
/**
 * A stable code such as `transaction.post`.
 */
command: string, 
/**
 * What the action was about, in the user's own words: a description, an account name.
 */
detail: string, };

export type UndoState = { 
/**
 * What Undo would reverse, or `null` if there is nothing to undo.
 */
undo: Reversible | null, 
/**
 * What Redo would bring back, or `null` if there is nothing to redo.
 */
redo: Reversible | null, };

export type Query = { "type": "book" } | { "type": "accounts" } | { "type": "history" } & HistoryQuery | { "type": "verify" } | { "type": "register" } & RegisterQuery | { "type": "transaction" } & TransactionQuery | { "type": "suggest" } & SuggestQuery | { "type": "transactionHistory" } & TransactionQuery;

export type HistoryQuery = { 
/**
 * How many change sets to return, newest first.
 */
limit: number, };

export type RegisterQuery = { 
/**
 * The account, by id or by path.
 */
account: string, 
/**
 * Which transactions to list, in the filter language: words to look for, and
 * `account:`, `amount>`, `amount<`, `amount:`, `from:`, `to:` and `state:` terms.
 */
filter: string, 
/**
 * The first row to return, counting from 0 among the transactions the filter keeps.
 */
offset: number, 
/**
 * How many rows to return. At most 1,000.
 */
limit: number, };

export type TransactionQuery = { id: string, };

export type SuggestQuery = { 
/**
 * What has been typed so far.
 */
text: string, 
/**
 * Only transactions that touch this account, by id or by path.
 */
account?: string, limit: number, };

export type Answer = { "type": "book" } & BookView | { "type": "accounts" } & AccountsView | { "type": "history" } & HistoryView | { "type": "verify" } & VerifyView | { "type": "register" } & RegisterView | { "type": "transaction" } & TransactionView | { "type": "suggest" } & SuggestionsView | { "type": "transactionHistory" } & TransactionHistoryView;

export type RegisterView = { account: AccountView, 
/**
 * How many transactions the account has.
 */
totalCount: number, 
/**
 * How many of them the filter keeps.
 */
matchCount: number, 
/**
 * The position of the first row returned, among those the filter keeps.
 */
offset: number, rows: Array<RegisterRow>, 
/**
 * The account's balance, and the parts of it that are cleared and reconciled, signed
 * the way a person reads them.
 */
balance: string, cleared: string, reconciled: string, 
/**
 * Filter terms that could not be understood, and so were left out.
 */
ignored: Array<string>, };

export type RegisterRow = { transactionId: string, 
/**
 * The row's position among those the filter keeps, counting from 0.
 */
index: number, date: string, number: string | null, description: string, 
/**
 * The memo on this account's split.
 */
memo: string, 
/**
 * What the transaction did to this account, in its own commodity, debits positive.
 */
amount: string, 
/**
 * The account's balance once this transaction is counted, signed the way a person
 * reads it. It counts every transaction, including those the filter hides.
 */
balance: string, state: ReconcileState, other: OtherSide, 
/**
 * Whether the register can edit it in place: every split is in the transaction's
 * currency. Others open in full.
 */
simple: boolean, };

export type OtherSide = { "type": "account" } & OtherAccount | { "type": "split" } & SplitCount | { "type": "none" };

export type OtherAccount = { id: string, path: string, };

export type SplitCount = { count: number, };

export type ReconcileState = "unreconciled" | "cleared" | "reconciled";

export type TransactionView = { id: string, date: string, number: string | null, description: string, notes: string, currency: CommodityView, enteredAt: string, splits: Array<SplitView>, 
/**
 * Whether every split is in the transaction's currency.
 */
simple: boolean, };

export type SplitView = { id: string, accountId: string, accountPath: string, 
/**
 * The commodity the account holds.
 */
commodity: CommodityView, 
/**
 * In the account's commodity, debits positive.
 */
quantity: string, 
/**
 * In the transaction's currency, debits positive.
 */
value: string, memo: string, action: string, state: ReconcileState, };

export type SuggestionsView = { 
/**
 * For each matching description, the latest transaction that had it.
 */
transactions: Array<TransactionView>, };

export type TransactionHistoryView = { 
/**
 * Oldest first.
 */
entries: Array<TransactionHistoryEntry>, };

export type TransactionHistoryEntry = { changeSet: ChangeSetView, actor: string, changes: Array<TransactionChange>, };

export type TransactionChange = { "type": "created" } | { "type": "deleted" } | { "type": "field" } & FieldChange | { "type": "splitAdded" } & SplitChange | { "type": "splitRemoved" } & SplitChange | { "type": "splitChanged" } & SplitFieldChange;

export type FieldChange = { 
/**
 * `date`, `number`, `description`, `notes` or `currency`.
 */
field: string, before: string, after: string, };

export type SplitChange = { account: string, 
/**
 * In the account's commodity, debits positive.
 */
amount: string, commodity: string, };

export type SplitFieldChange = { 
/**
 * The account the split is in, after the change.
 */
account: string, 
/**
 * `account`, `amount`, `value`, `memo`, `action` or `state`.
 */
field: string, before: string, after: string, };

export type BookView = { id: string, name: string, baseCurrency: CommodityView, 
/**
 * The book's folder, or `null` for a book held in memory.
 */
path: string | null, schemaVersion: number, accountCount: number, transactionCount: number, createdAt: string, undo: UndoState, };

export type CommodityView = { id: string, kind: CommodityKind, code: string, 
/**
 * An English name. For currencies, the interface shows its own localised name.
 */
name: string, 
/**
 * How many decimal places an amount of this commodity has.
 */
scale: number, };

export type CommodityKind = "currency" | "security" | "other";

export type AccountKind = "asset" | "liability" | "equity" | "income" | "expense";

export type AccountsView = { 
/**
 * Every account, parents before their children, siblings in display order. Read top
 * to bottom with `depth` as the indent, it is the chart of accounts.
 */
accounts: Array<AccountView>, baseCurrency: CommodityView, totals: Totals, };

export type AccountView = { id: string, parentId: string | null, name: string, 
/**
 * The full path, such as `Assets:Checking`.
 */
path: string, code: string | null, kind: AccountKind, commodity: CommodityView, placeholder: boolean, hidden: boolean, 
/**
 * 0 for a top-level account.
 */
depth: number, hasChildren: boolean, 
/**
 * What has been posted to this account itself, in its own commodity, signed the way
 * a person reads it: positive for money held, owed, earned or spent.
 */
balance: string, 
/**
 * The balance including every sub-account, or `null` when some sub-account holds a
 * different commodity and the figures cannot simply be added.
 */
total: string | null, };

export type Totals = { assets: string, 
/**
 * What is owed, as a positive figure.
 */
liabilities: string, 
/**
 * Assets less liabilities.
 */
netWorth: string, 
/**
 * How many asset and liability accounts with a balance hold some other commodity,
 * and so are left out of these figures until prices can convert them.
 */
accountsLeftOut: number, };

export type HistoryView = { 
/**
 * Newest first.
 */
entries: Array<HistoryEntryView>, undo: UndoState, };

export type HistoryEntryView = { changeSet: ChangeSetView, actor: string, 
/**
 * How many rows it altered.
 */
changes: number, 
/**
 * Whether a later change set has reversed it.
 */
reverted: boolean, };

export type ChangeSetView = { id: string, 
/**
 * Its position in this copy of the book's history, counting from 1.
 */
seq: number, kind: ChangeKind, command: string, detail: string, at: string, };

export type ChangeKind = "do" | "undo" | "redo";

export type VerifyView = { healthy: boolean, problems: Array<ProblemView>, };

export type ProblemView = { code: string, 
/**
 * An English description, for logs and as a fallback.
 */
message: string, };

export type Session = { 
/**
 * The open book, or `null` when the interface should offer to open or create one.
 */
book: BookView | null, };

export type NewBookRequest = { name: string, 
/**
 * The ISO code of the currency the book is kept in.
 */
currency: string, 
/**
 * Whether to begin with a small household chart of accounts.
 */
starterAccounts: boolean, };

export type CurrencyChoice = { code: string, 
/**
 * An English name. The interface shows its own localised name where it has one.
 */
name: string, scale: number, };

export type ImportReport = { 
/**
 * The name of the file it came from.
 */
source: string, 
/**
 * How the file was saved: `xml`, `compressed_xml` or `sqlite`.
 */
format: string, commodities: number, accounts: number, transactions: number, splits: number, 
/**
 * How many accounts' balances were checked, once written, against the file.
 */
balancesChecked: number, notes: Array<ImportNote>, };

export type ImportNote = { 
/**
 * A stable code such as `import.prices`, for the interface to put into words.
 */
code: string, count: number, 
/**
 * Particulars in English: a few examples, or what was done.
 */
detail: string, };

export type ImportOutcome = { session: Session, 
/**
 * `null` when the person closed the file or folder picker without choosing.
 */
report: ImportReport | null, };

export type ErrorReport = { 
/**
 * A stable code such as `transaction.unbalanced`, for the interface to translate.
 */
code: string, 
/**
 * An English description, for logs and as a fallback.
 */
message: string, 
/**
 * The particulars, by name, to place in the translated sentence: the amount a
 * transaction is out by, the account name that was not found.
 */
details: { [key in string]: string }, };
