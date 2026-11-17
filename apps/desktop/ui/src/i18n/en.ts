// Every word the interface shows, in English, each under a stable id.
//
// Nothing a person reads is written anywhere else in the interface. A translation is a
// file with these same ids and its own sentences. Sentences are ICU messages: `{name}`
// is filled in, and `{count, plural, ...}` chooses wording by number.
//
// Write sentence case. Use the typographic apostrophe (’), not the plain one, which ICU
// treats as an escape character.

export const english = {
  "app.name": "Books",
  "app.loading": "Opening your book",
  "app.retry": "Try again",

  "nav.sections": "Sections",
  "nav.accounts": "Accounts",
  "nav.history": "History",
  "book.close": "Close book",

  "undo.label": "Undo",
  "redo.label": "Redo",
  "undo.describe": "Undo: {action}",
  "redo.describe": "Redo: {action}",
  "undo.nothing": "Nothing to undo",
  "redo.nothing": "Nothing to redo",
  "undo.done": "Undone: {action}",
  "redo.done": "Redone: {action}",

  // What a recorded action is called. The engine names actions by code.
  "action.book.create": "Create book “{detail}”",
  "action.book.import": "Import “{detail}” from GnuCash",
  "action.book.sample": "Add {detail} made-up transactions",
  "action.account.create": "Add account “{detail}”",
  "action.transaction.post": "Post transaction “{detail}”",
  "action.transaction.edit": "Change “{detail}”",
  "action.transaction.delete": "Delete “{detail}”",
  "action.transaction.clear": "Mark “{detail}” cleared",
  "action.transaction.unclear": "Mark “{detail}” not cleared",
  "action.unknown": "{command}",

  // The register: one account's transactions.
  "register.subtitle": "{path} · {commodity}",
  "register.sidebar.label": "Accounts",
  "register.tile.balance": "Balance",
  "register.tile.cleared": "Cleared",
  "register.tile.reconciled": "Reconciled",
  "register.tile.count": "{count, plural, one {# transaction} other {# transactions}}",
  "register.tile.clearedSub": "Including reconciled",
  "register.search.label": "Filter transactions",
  "register.search.placeholder": "Search, or try amount>50, account:groceries, from:2026-01",
  "register.showing": "Showing {shown, number} of {total, number}",
  "register.ignored": "Not understood, so left out: {terms}",
  "register.new": "New transaction",
  "register.table.caption": "Transactions in {account}",
  "register.column.date": "Date",
  "register.column.number": "No.",
  "register.column.description": "Description",
  "register.column.account": "Account",
  "register.column.status": "Status",
  "register.column.balance": "Balance",
  "register.debit.asset": "In",
  "register.credit.asset": "Out",
  "register.debit.liability": "Payment",
  "register.credit.liability": "Charge",
  "register.debit.equity": "Decrease",
  "register.credit.equity": "Increase",
  "register.debit.income": "Refund",
  "register.credit.income": "Income",
  "register.debit.expense": "Expense",
  "register.credit.expense": "Refund",
  "register.other.split": "Split across {count} accounts",
  "register.other.none": "No other account",
  "register.state.cleared": "Cleared",
  "register.state.reconciled": "Reconciled",
  "register.announce.cleared": "Marked “{description}” cleared",
  "register.announce.uncleared": "Marked “{description}” not cleared",
  "register.loadingRow": "Loading",
  "register.empty.title": "No transactions yet",
  "register.empty.body": "Type the first one in the row at the bottom.",
  "register.noMatch.title": "No transactions match",
  "register.noMatch.body": "Try other words, or clear the filter.",
  "register.noMatch.clear": "Clear filter",
  "register.saved": "Saved “{description}”",
  "register.deleted": "Deleted “{description}”",
  "register.keys":
    "Up and down to move, Enter to edit, Space to mark cleared, Delete to delete, H for history.",

  "editor.date": "Date",
  "editor.number": "Number",
  "editor.description": "Description",
  "editor.account": "Account",
  "editor.memo": "Memo",
  "editor.save": "Save",
  "editor.cancel": "Cancel",
  "editor.splits": "Show splits",
  "editor.addSplit": "Add split",
  "editor.removeSplit": "Remove this split",
  "editor.balanced": "Balanced",
  "editor.outOfBalance": "Out of balance by {amount}",
  "editor.history": "History",
  "editor.delete": "Delete",
  "editor.new": "New transaction",
  "editor.loading": "Opening the transaction",
  "editor.problem.amount": "That figure can’t be read. Use digits, and + − × ÷ for a sum.",
  "editor.problem.account": "Choose an account for this amount.",
  "editor.problem.unbalanced": "The splits are out of balance by {amount}.",
  "editor.problem.date": "That date can’t be read. Try {example}.",
  "editor.problem.nothing": "Enter an amount and an account first.",
  "editor.suggestions": "Earlier transactions",
  "editor.accounts": "Accounts",
  "editor.readOnly":
    "This transaction moves money between currencies. Editing those arrives with investments; for now it can be viewed here.",

  "confirm.reconciled.title": "Change a reconciled transaction?",
  "confirm.reconciled.body":
    "The split in {account} has been reconciled against a statement. Changing it will put that reconciliation out.",
  "confirm.reconciled.change": "Change it anyway",
  "confirm.reconciled.delete": "Delete it anyway",
  "confirm.cancel": "Cancel",

  // A transaction's history, in a drawer.
  "history.title": "History of “{description}”",
  "history.close": "Close",
  "history.by": "by {actor}",
  "history.undo": "Undone",
  "history.redo": "Redone",
  "history.created": "Entered",
  "history.deleted": "Deleted",
  "history.field": "{field}: {before} → {after}",
  "history.splitAdded": "{account}: {amount}",
  "history.splitRemoved": "Removed {account}: {amount}",
  "history.splitChanged": "{account} · {field}: {before} → {after}",
  "history.blank": "blank",
  "history.splits": "Splits",
  "history.details": "Details of “{description}”",
  "history.heading": "What has been done to it",
  "history.none": "Nothing has been recorded for it.",
  "history.gone": "This transaction has been deleted. Its history is kept.",
  "field.date": "Date",
  "field.number": "Number",
  "field.description": "Description",
  "field.notes": "Notes",
  "field.currency": "Currency",
  "field.account": "Account",
  "field.amount": "Amount",
  "field.value": "Value",
  "field.memo": "Memo",
  "field.action": "Action",
  "field.state": "Status",
  "state.unreconciled": "not cleared",
  "state.cleared": "cleared",
  "state.reconciled": "reconciled",

  // Everything done to the book.
  "historyScreen.title": "History",
  "historyScreen.subtitle": "Everything done to this book, newest first",
  "historyScreen.caption": "Changes to this book",
  "historyScreen.when": "When",
  "historyScreen.what": "What",
  "historyScreen.who": "Who",
  "historyScreen.rows": "Rows changed",
  "historyScreen.undone": "Undone",
  "historyScreen.undoOf": "Undo: {action}",
  "historyScreen.redoOf": "Redo: {action}",

  // Bringing a GnuCash book across.
  "welcome.import": "Import from GnuCash",
  "welcome.importing": "Importing. A large book takes a few seconds.",
  "import.title": "Imported {source}",
  "import.summary":
    "{accounts, plural, one {# account} other {# accounts}} and {transactions, plural, one {# transaction} other {# transactions}} came across.",
  "import.checked":
    "Every account’s balance was checked against the file, and all {count} match exactly.",
  "import.notes": "Adjusted or not brought across",
  "import.none": "Nothing needed adjusting.",
  "import.close": "Close",
  "import.note.prices": "{count, plural, one {# price} other {# prices}}, not brought across yet",
  "import.note.scheduled":
    "{count, plural, one {# scheduled transaction} other {# scheduled transactions}}, not brought across yet",
  "import.note.templates":
    "{count, plural, one {# template} other {# templates}} for scheduled transactions, not brought across yet",
  "import.note.budgets":
    "{count, plural, one {# budget} other {# budgets}}, not brought across yet",
  "import.note.lots":
    "{count, plural, one {# lot} other {# lots}}, not brought across; gains will be worked out from trades",
  "import.note.business":
    "{count, plural, one {# business record} other {# business records}}, not brought across yet",
  "import.note.other":
    "{count, plural, one {# other record} other {# other records}}, not brought across",
  "import.note.voided":
    "{count, plural, one {# voided transaction} other {# voided transactions}}, kept with zero amounts as GnuCash keeps them",
  "import.note.imbalance":
    "{count, plural, one {# transaction} other {# transactions}} that did not balance, balanced into an Imbalance account as GnuCash does",
  "import.note.quantity_aligned":
    "{count, plural, one {# quantity} other {# quantities}} set to match their value, as GnuCash does on loading",
  "import.note.renamed_account":
    "{count, plural, one {# account} other {# accounts}} renamed, for a colon in the name or a name a sibling already had",
  "import.note.commodity_renamed":
    "{count, plural, one {# commodity symbol} other {# commodity symbols}} changed to be usable",
  "import.note.orphan_account":
    "{count, plural, one {# account} other {# accounts}} whose parent was missing, placed at the top",
  "import.note.placeholder_cleared":
    "{count, plural, one {# placeholder account} other {# placeholder accounts}} with postings, made postable",
  "import.note.unusual_nesting":
    "{count, plural, one {# account} other {# accounts}} under a different kind of account",
  "import.note.extra_precision":
    "{count, plural, one {# commodity} other {# commodities}} given more decimal places, to keep every amount exact",
  "import.note.unknown_account":
    "{count, plural, one {# transaction} other {# transactions}} set aside: an account it uses is not in the file",
  "import.note.inexact_amount":
    "{count, plural, one {# transaction} other {# transactions}} set aside: an amount cannot be written exactly",
  "import.note.missing_currency":
    "{count, plural, one {# transaction} other {# transactions}} set aside: no currency",
  "import.note.bad_date":
    "{count, plural, one {# transaction} other {# transactions}} set aside: no readable date",
  "import.note.no_splits":
    "{count, plural, one {# transaction} other {# transactions}} set aside: no splits",
  "import.note.opposite_signs":
    "{count, plural, one {# transaction} other {# transactions}} set aside: a value and quantity pull opposite ways",
  "import.note.account_without_commodity":
    "{count, plural, one {# account} other {# accounts}} with no commodity, given the book’s currency",
  "import.note.unknown_account_type":
    "{count, plural, one {# account} other {# accounts}} of a type this version does not know, made assets",
  "import.note.new_ids":
    "{count, plural, one {# record} other {# records}} given a new id, because GnuCash’s could not be used",

  "accounts.title": "Accounts",
  "accounts.subtitle": "{book}, kept in {currency}",
  "accounts.sidebar.label": "Kinds of account",
  "accounts.sidebar.heading": "Show",
  "accounts.filter.all": "All accounts",
  "accounts.kind.asset": "Assets",
  "accounts.kind.liability": "Liabilities",
  "accounts.kind.equity": "Equity",
  "accounts.kind.income": "Income",
  "accounts.kind.expense": "Expenses",
  "accounts.tile.netWorth": "Net worth",
  "accounts.tile.netWorth.sub": "Assets less liabilities",
  "accounts.tile.assets": "Assets",
  "accounts.tile.liabilities": "Liabilities",
  "accounts.count": "{count, plural, one {# account} other {# accounts}}",
  "accounts.leftOut":
    "{count, plural, one {# account in another currency is} other {# accounts in other currencies are}} not included in these figures yet.",
  "accounts.search.label": "Search accounts",
  "accounts.search.placeholder": "Search by name or number",
  "accounts.table.caption": "Chart of accounts",
  "accounts.column.account": "Account",
  "accounts.column.balance": "Balance",
  "accounts.mixed": "Mixed currencies",
  "accounts.expand": "Show the accounts in {name}",
  "accounts.collapse": "Hide the accounts in {name}",
  "accounts.empty.title": "No accounts yet",
  "accounts.empty.body": "This book was started without a chart of accounts.",
  "accounts.noMatch.title": "No accounts match",
  "accounts.noMatch.body": "Try a different name, or clear the search.",
  "accounts.noMatch.clear": "Clear search",

  "amount.negative": "minus {amount}",

  "welcome.title": "Open a book or start a new one",
  "welcome.body":
    "A book is a folder on this computer. It holds your accounts and everything posted to them.",
  "welcome.open": "Open a book",
  "welcome.new": "Start a new book",

  "newBook.title": "Start a new book",
  "newBook.name": "Name",
  "newBook.name.hint": "For example Household, or the name of your business.",
  "newBook.currency": "Currency",
  "newBook.currency.hint":
    "The currency you keep these books in. Accounts in other currencies can be added later.",
  "newBook.starter": "Start with a household chart of accounts",
  "newBook.where": "Next you choose where to keep it. A folder with the book’s name is made there.",
  "newBook.create": "Choose a folder and create",
  "newBook.cancel": "Cancel",
  "newBook.close": "Close",

  "error.dismiss": "Dismiss",
  "error.engine.unreachable": "The app could not reach its engine. {message}",
  "error.store.not_a_book": "That folder does not hold a book.",
  "error.store.already_exists":
    "That folder already holds a book. Open it instead, or choose another place.",
  "error.store.newer_schema":
    "This book was last used by a newer version of the app. Update the app to open it.",
  "error.book.name_required": "Give the book a name.",
  "error.book.unknown_currency": "{code} is not a currency this version knows.",
  "error.book.missing": "That folder holds a database with no book in it.",
  "error.import.not_gnucash": "That file is not a GnuCash book.",
  "error.import.first_format":
    "That book uses GnuCash’s first file format. Open it in GnuCash and save it again, then import it.",
  "error.import.damaged": "That GnuCash file is damaged and could not be read.",
  "error.import.balance_mismatch":
    "The import was stopped because an account’s balance did not match the file. Nothing was kept.",
  "error.transaction.not_found": "That transaction is no longer in the book.",
  "error.transaction.reconciled":
    "The split in {account} has been reconciled, so it was left as it was.",
  "error.transaction.unbalanced": "The splits are out of balance by {difference} {currency}.",
  "error.transaction.value_required":
    "Split {split} is in an account that holds another currency. Entering what it is worth arrives with investments.",
  "error.transaction.placeholder_account":
    "That account only groups others. Choose one of the accounts inside it.",
  "error.transaction.invalid_date": "{text} can’t be read as a date.",
  "error.transaction.account_not_involved": "That transaction has no split in {account}.",
  "error.amount.invalid": "{text} can’t be read as a figure.",
  "error.amount.too_precise": "{text} has more decimal places than the {allowed} this allows.",
  "error.account.not_found": "There is no account called {reference}.",
  "error.account.ambiguous": "{reference} could be any of: {candidates}.",
  "error.shell.no_book": "No book is open.",
} as const;

export type MessageId = keyof typeof english;

export function isMessageId(id: string): id is MessageId {
  return Object.hasOwn(english, id);
}
