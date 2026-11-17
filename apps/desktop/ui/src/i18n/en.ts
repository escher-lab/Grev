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
  "action.account.create": "Add account “{detail}”",
  "action.transaction.post": "Post transaction “{detail}”",
  "action.unknown": "{command}",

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
} as const;

export type MessageId = keyof typeof english;

export function isMessageId(id: string): id is MessageId {
  return Object.hasOwn(english, id);
}
