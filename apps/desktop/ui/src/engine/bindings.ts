// Generated from the Rust types in crates/grev-app/src/api.rs. Do not edit by hand.
// To regenerate: cargo run -p grev-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts

export type Command = { "type": "createAccount" } & CreateAccount | { "type": "editAccount" } & EditAccount | { "type": "moveAccount" } & MoveAccount | { "type": "closeAccount" } & AccountNamed | { "type": "reopenAccount" } & AccountNamed | { "type": "deleteAccount" } & AccountNamed | { "type": "postTransaction" } & PostTransaction | { "type": "editTransaction" } & EditTransaction | { "type": "deleteTransaction" } & DeleteTransaction | { "type": "setCleared" } & SetCleared | { "type": "importStatement" } & ImportStatement | { "type": "saveCsvLayout" } & SaveCsvLayout | { "type": "deleteCsvLayout" } & LayoutRef | { "type": "chooseForLine" } & ChooseForLine | { "type": "enterLines" } & EnterLines | { "type": "matchLine" } & MatchLine | { "type": "dismissLines" } & LineIds | { "type": "restoreLines" } & LineIds | { "type": "createRule" } & RuleInput | { "type": "editRule" } & EditRule | { "type": "moveRule" } & MoveRule | { "type": "deleteRule" } & RuleRef | { "type": "finishReconciliation" } & FinishReconciliation | { "type": "saveReconciliation" } & SaveReconciliation | { "type": "reopenReconciliation" } & ReconciliationRef | { "type": "createSchedule" } & ScheduleInput | { "type": "editSchedule" } & EditSchedule | { "type": "deleteSchedule" } & ScheduleRef | { "type": "enterScheduled" } & ScheduledDates | { "type": "skipScheduled" } & ScheduledDates | { "type": "enterDueSchedules" } & ScheduleDay | { "type": "createBudget" } & BudgetInput | { "type": "editBudget" } & EditBudget | { "type": "deleteBudget" } & BudgetRef | { "type": "setBudgetAmounts" } & SetBudgetAmounts | { "type": "setYearStart" } & SetYearStart | { "type": "saveReport" } & SaveReport | { "type": "editReport" } & EditReport | { "type": "deleteReport" } & SavedReportRef | { "type": "addDocuments" } & AddDocuments | { "type": "editDocument" } & EditDocument | { "type": "linkDocument" } & DocumentLink | { "type": "unlinkDocument" } & DocumentLink | { "type": "fileDocuments" } & DocumentIds | { "type": "returnDocuments" } & DocumentIds | { "type": "deleteDocuments" } & DocumentIds | { "type": "readAgain" } & DocumentIds | { "type": "confirmDocument" } & ConfirmDocument | { "type": "linkSureMatches" } & LinkSureMatches | { "type": "supersedeDocument" } & SupersedeDocument | { "type": "setRetention" } & SetRetention | { "type": "removeOriginals" } & RemoveOriginals | { "type": "createSecurity" } & SecurityInput | { "type": "editSecurity" } & EditSecurity | { "type": "deleteSecurity" } & SecurityRef | { "type": "setPrice" } & SetPrice | { "type": "deletePrices" } & PriceIds | { "type": "importPrices" } & PriceFileInput | { "type": "addFetchedPrices" } & AddFetchedPrices | { "type": "enterTrade" } & TradeInput | { "type": "markTrade" } & MarkTrade | { "type": "editTrade" } & EditTrade | { "type": "setInvestmentSettings" } & InvestmentSettingsInput | { "type": "setAccountInvesting" } & AccountInvestingInput | { "type": "setBusinessDetails" } & BusinessDetailsInput | { "type": "createContact" } & ContactInput | { "type": "editContact" } & EditContact | { "type": "deleteContact" } & ContactRef | { "type": "saveTerms" } & SaveTerms | { "type": "deleteTerms" } & TermsRef | { "type": "saveTaxRate" } & SaveTaxRate | { "type": "deleteTaxRate" } & TaxRef | { "type": "saveTaxCode" } & SaveTaxCode | { "type": "deleteTaxCode" } & TaxRef | { "type": "installTaxPack" } & InstallTaxPack | { "type": "importTaxRates" } & TaxRateFileInput | { "type": "saveSeries" } & SaveSeries | { "type": "saveInvoice" } & SaveInvoice | { "type": "deleteInvoice" } & InvoiceRef | { "type": "issueInvoice" } & IssueInvoice | { "type": "cancelInvoice" } & CancelInvoice | { "type": "postBill" } & IssueInvoice | { "type": "reopenBill" } & InvoiceRef | { "type": "markSent" } & MarkSent | { "type": "saveInvoiceFile" } & SaveInvoiceFile | { "type": "setTemplate" } & SetTemplate | { "type": "recordPayment" } & RecordPayment | { "type": "editPayment" } & EditPayment | { "type": "allocate" } & Allocate | { "type": "unallocate" } & Unallocate | { "type": "saveJob" } & SaveJob | { "type": "deleteJob" } & JobRef | { "type": "issueQuote" } & InvoiceRef | { "type": "acceptQuote" } & InvoiceRef | { "type": "declineQuote" } & InvoiceRef | { "type": "quoteToInvoice" } & InvoiceRef | { "type": "repeatInvoice" } & RepeatInvoice | { "type": "sendReminder" } & SendReminder | { "type": "undo" } | { "type": "undoConfirmed" } | { "type": "redo" };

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
 * The commodity the account holds: a currency's code such as `EUR`, or a security's
 * id, code or `EXCHANGE:CODE`. Leave out to take the parent's commodity or, at the top
 * level, the book's base currency.
 */
commodity?: string, 
/**
 * A reference number, as in a numbered chart of accounts.
 */
code?: string, 
/**
 * A placeholder groups other accounts and cannot be posted to.
 */
placeholder: boolean, 
/**
 * A line about what it is for.
 */
description?: string, notes?: string, 
/**
 * Its place among the accounts beside it, closed ones counted too, from 0. Leave out for
 * the last.
 */
position?: number, 
/**
 * What it holds or owes already on the day it is opened.
 */
opening?: OpeningBalance, };

export type OpeningBalance = { 
/**
 * In the account's own currency, signed the way a person reads it: positive for money held,
 * or owed. Nothing is entered for an empty amount, or for nought.
 */
amount: string, 
/**
 * The day it stood at that, as `YYYY-MM-DD`.
 */
date: string, 
/**
 * What one unit of the account's currency was worth that day in the book's, where they
 * differ. Leave out for the book's own rate.
 */
rate?: string, };

export type EditAccount = { 
/**
 * The account, by id or path.
 */
account: string, name?: string, 
/**
 * Its reference number. Empty takes it off.
 */
code?: string, description?: string, notes?: string, 
/**
 * Whether it only groups others. One that is posted to cannot.
 */
placeholder?: boolean, kind?: AccountKind, 
/**
 * What it holds, as in [`CreateAccount`].
 */
commodity?: string, 
/**
 * The account it is to be in, by id or path. Empty for the top level.
 */
parent?: string, 
/**
 * Its place among the accounts beside it, closed ones counted too, from 0.
 */
position?: number, };

export type MoveAccount = { 
/**
 * The account, by id or path.
 */
account: string, 
/**
 * The account it is to be in, by id or path. Empty for the top level. Leave out to stay
 * in the one it is in.
 */
parent?: string, 
/**
 * Its place among the accounts beside it, closed ones counted too, from 0. Leave out to
 * stay where it is, or to go last in another account.
 */
position?: number, };

export type AccountNamed = { 
/**
 * The account, by id or path.
 */
account: string, };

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
currency?: string, notes?: string, splits: Array<NewSplit>, 
/**
 * Who it is with: a contact by id, number or name. Leave out, or empty, for no one.
 */
contact?: string, };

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
confirmReconciled: boolean, 
/**
 * Who it is with: a contact by id, number or name, or empty for no one. Leave out to keep
 * whoever it is with now.
 */
contact?: string, };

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

export type CommandResult = { "type": "accountCreated" } & Created | { "type": "accountEdited" } & Created | { "type": "accountMoved" } & Created | { "type": "accountClosed" } & Created | { "type": "accountReopened" } & Created | { "type": "accountDeleted" } & Created | { "type": "transactionPosted" } & Created | { "type": "transactionEdited" } & Created | { "type": "transactionDeleted" } & Created | { "type": "clearedChanged" } & Created | { "type": "statementImported" } & ImportedStatement | { "type": "layoutSaved" } & Created | { "type": "layoutDeleted" } & Created | { "type": "lineChosen" } & Created | { "type": "linesEntered" } & Counted | { "type": "lineMatched" } & Created | { "type": "linesDismissed" } & Counted | { "type": "linesRestored" } & Counted | { "type": "ruleCreated" } & Created | { "type": "ruleEdited" } & Created | { "type": "ruleMoved" } & Created | { "type": "ruleDeleted" } & Created | { "type": "reconciliationFinished" } & Created | { "type": "reconciliationSaved" } & Counted | { "type": "reconciliationReopened" } & Created | { "type": "scheduleCreated" } & Created | { "type": "scheduleEdited" } & Created | { "type": "scheduleDeleted" } & Created | { "type": "scheduledEntered" } & EnteredSchedules | { "type": "scheduledSkipped" } & Counted | { "type": "dueSchedulesEntered" } & EnteredSchedules | { "type": "budgetCreated" } & Created | { "type": "budgetEdited" } & Created | { "type": "budgetDeleted" } & Created | { "type": "budgetAmountsSet" } & Created | { "type": "yearStartSet" } & SetYearStart | { "type": "reportSaved" } & Created | { "type": "reportEdited" } & Created | { "type": "reportDeleted" } & Created | { "type": "documentsAdded" } & AddedDocuments | { "type": "documentEdited" } & Created | { "type": "documentLinked" } & Created | { "type": "documentUnlinked" } & Created | { "type": "documentsFiled" } & Counted | { "type": "documentsReturned" } & Counted | { "type": "documentsDeleted" } & Counted | { "type": "readingAgain" } & Counted | { "type": "documentConfirmed" } & ConfirmedDocument | { "type": "sureMatchesLinked" } & Counted | { "type": "documentSuperseded" } & Created | { "type": "retentionSet" } & SetRetention | { "type": "originalsRemoved" } & RemovedOriginals | { "type": "securityCreated" } & Created | { "type": "securityEdited" } & Created | { "type": "securityDeleted" } & Created | { "type": "priceSet" } & Created | { "type": "pricesDeleted" } & Counted | { "type": "pricesImported" } & Counted | { "type": "pricesFetched" } & Counted | { "type": "tradeEntered" } & Created | { "type": "tradeMarked" } & Created | { "type": "tradeEdited" } & Created | { "type": "investmentSettingsSet" } & InvestmentSettingsInput | { "type": "accountInvestingSet" } & AccountInvestingInput | { "type": "businessSet" } | { "type": "contactCreated" } & Created | { "type": "contactEdited" } & Created | { "type": "contactDeleted" } & Created | { "type": "termsSaved" } & Created | { "type": "termsDeleted" } & Created | { "type": "taxRateSaved" } & Created | { "type": "taxRateDeleted" } & Created | { "type": "taxCodeSaved" } & Created | { "type": "taxCodeDeleted" } & Created | { "type": "taxPackInstalled" } & TaxPackInstalled | { "type": "taxRatesImported" } & Counted | { "type": "seriesSaved" } & Created | { "type": "invoiceSaved" } & Created | { "type": "invoiceDeleted" } & Created | { "type": "invoiceIssued" } & IssuedInvoice | { "type": "invoiceCancelled" } & IssuedInvoice | { "type": "billPosted" } & IssuedInvoice | { "type": "billReopened" } & Created | { "type": "invoiceMarkedSent" } & Created | { "type": "invoiceFileSaved" } & SavedInvoiceFile | { "type": "templateSet" } & TemplateSet | { "type": "paymentRecorded" } & Created | { "type": "paymentEdited" } & Created | { "type": "allocated" } & Counted | { "type": "unallocated" } & Counted | { "type": "jobSaved" } & Created | { "type": "jobDeleted" } & Created | { "type": "quoteIssued" } & IssuedQuote | { "type": "quoteAccepted" } & Created | { "type": "quoteDeclined" } & Created | { "type": "quoteConverted" } & Created | { "type": "invoiceRepeated" } & RepeatedInvoice | { "type": "reminderSent" } & SentReminder | { "type": "undone" } & Reversible | { "type": "redone" } & Reversible | { "type": "nothingToUndo" } | { "type": "nothingToRedo" };

export type Created = { id: string, };

export type Counted = { count: number, };

export type EnteredSchedules = { count: number, invoices: number, drafts: number, };

export type Reversible = { 
/**
 * A stable code such as `transaction.post`.
 */
command: string, 
/**
 * What the action was about, in the user's own words: a description, an account name.
 */
detail: string, 
/**
 * Whether undoing it would take back something that has gone out, such as a document
 * marked as sent, so that the person is asked first.
 */
asks: boolean, };

export type UndoState = { 
/**
 * What Undo would reverse, or `null` if there is nothing to undo.
 */
undo: Reversible | null, 
/**
 * What Redo would bring back, or `null` if there is nothing to redo.
 */
redo: Reversible | null, };

export type Query = { "type": "book" } | { "type": "accounts" } | { "type": "accountUses" } & AccountNamed | { "type": "dayRate" } & DayRateQuery | { "type": "history" } & HistoryQuery | { "type": "verify" } | { "type": "register" } & RegisterQuery | { "type": "transaction" } & TransactionQuery | { "type": "suggest" } & SuggestQuery | { "type": "transactionHistory" } & TransactionQuery | { "type": "previewStatement" } & PreviewStatement | { "type": "statements" } | { "type": "inbox" } & InboxQuery | { "type": "inboxLine" } & LineQuery | { "type": "rules" } | { "type": "testRule" } & TestRule | { "type": "reconcile" } & ReconcileQuery | { "type": "schedules" } & ScheduleDay | { "type": "scheduleDates" } & ScheduleDatesQuery | { "type": "budgets" } | { "type": "budget" } & BudgetQuery | { "type": "reports" } | { "type": "report" } & ReportQuery | { "type": "reportFile" } & ReportFileQuery | { "type": "overview" } & OverviewQuery | { "type": "explore" } & ExploreQuery | { "type": "savedReport" } & SavedReportRef | { "type": "reconciliationReport" } & ReconciliationReportQuery | { "type": "documents" } & DocumentsQuery | { "type": "document" } & DocumentQuery | { "type": "documentOriginal" } & DocumentQuery | { "type": "documentHistory" } & DocumentQuery | { "type": "documentPage" } & DocumentPageQuery | { "type": "documentThumbnail" } & DocumentQuery | { "type": "documentReview" } & DocumentReviewQuery | { "type": "keeping" } | { "type": "documentSpace" } | { "type": "looseOriginals" } | { "type": "securities" } | { "type": "priceList" } | { "type": "priceHistory" } & PriceHistoryQuery | { "type": "previewPrices" } & PriceFileInput | { "type": "priceFetchPlan" } & PriceFetchQuery | { "type": "tradePreview" } & TradePreviewQuery | { "type": "tradeDraft" } & TradeDraftQuery | { "type": "holdings" } | { "type": "lots" } & LotsQuery | { "type": "investmentSettings" } | { "type": "investments" } & InvestmentsQuery | { "type": "securityPage" } & SecurityPageQuery | { "type": "performance" } & PerformanceQuery | { "type": "investmentReport" } & InvestmentReportQuery | { "type": "business" } | { "type": "contacts" } & ContactsQuery | { "type": "contact" } & ContactRef | { "type": "terms" } | { "type": "taxCodes" } & TaxCodesQuery | { "type": "taxPacks" } | { "type": "previewTaxRates" } & TaxRateFileInput | { "type": "series" } | { "type": "invoices" } & InvoicesQuery | { "type": "invoice" } & InvoiceRef | { "type": "invoicePreview" } & IssueInvoice | { "type": "invoiceFile" } & InvoiceFileQuery | { "type": "template" } & TemplateQuery | { "type": "openItems" } & OpenItemsQuery | { "type": "paymentDraft" } & PaymentDraftQuery | { "type": "ageing" } & AgeingQuery | { "type": "contactPage" } & ContactRef | { "type": "payments" } & PaymentsQuery | { "type": "jobs" } & JobsQuery | { "type": "job" } & JobRef | { "type": "costsToCharge" } & CostsQuery | { "type": "businessReport" } & BusinessReportQuery | { "type": "reminders" } & RemindersQuery | { "type": "statementLetter" } & StatementLetterQuery | { "type": "reminderLetter" } & SendReminder;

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
 * `account:`, `amount>`, `amount<`, `amount:`, `from:`, `to:`, `state:`, `money:` and
 * `document:` terms.
 */
filter: string, 
/**
 * The first row to return, counting from 0 among the transactions the filter keeps.
 */
offset: number, 
/**
 * How many rows to return. At most 1,000.
 */
limit: number, 
/**
 * Whether the accounts below it are shown with it: a row for each of them in each
 * transaction, as its own register shows it.
 */
subaccounts: boolean, 
/**
 * Only transactions that also touch one of these accounts, by id or by path.
 */
with: Array<string>, 
/**
 * A currency, by code, to show each row in besides its own, converted on its own date as
 * a report converts it. Leave out for none.
 */
currency?: string, 
/**
 * With `currency`: the day the balance is converted on, at the price and rate that day, as
 * a report's balance on that day is. Leave out for today.
 */
on?: string, };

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

export type Answer = { "type": "book" } & BookView | { "type": "accounts" } & AccountsView | { "type": "accountUses" } & AccountUsesView | { "type": "dayRate" } & DayRateView | { "type": "history" } & HistoryView | { "type": "verify" } & VerifyView | { "type": "register" } & RegisterView | { "type": "transaction" } & TransactionView | { "type": "suggest" } & SuggestionsView | { "type": "transactionHistory" } & TransactionHistoryView | { "type": "previewStatement" } & StatementPreview | { "type": "statements" } & StatementsView | { "type": "inbox" } & InboxView | { "type": "inboxLine" } & InboxLineView | { "type": "rules" } & RulesView | { "type": "testRule" } & RuleTestView | { "type": "reconcile" } & ReconcileView | { "type": "schedules" } & SchedulesView | { "type": "scheduleDates" } & ScheduleDatesView | { "type": "budgets" } & BudgetsView | { "type": "budget" } & BudgetView | { "type": "reports" } & ReportsView | { "type": "report" } & ReportView | { "type": "reportFile" } & ReportFileView | { "type": "overview" } & OverviewView | { "type": "explore" } & ExploreView | { "type": "savedReport" } & SavedReportView | { "type": "reconciliationReport" } & ReconciliationReportView | { "type": "documents" } & DocumentsView | { "type": "document" } & DocumentView | { "type": "documentOriginal" } & DocumentOriginalView | { "type": "documentHistory" } & DocumentHistoryView | { "type": "documentPage" } & DocumentPageView | { "type": "documentThumbnail" } & DocumentThumbnailView | { "type": "documentReview" } & DocumentReviewView | { "type": "keeping" } & KeepingView | { "type": "documentSpace" } & DocumentSpaceView | { "type": "looseOriginals" } & LooseOriginalsView | { "type": "securities" } & SecuritiesView | { "type": "priceList" } & PriceListView | { "type": "priceHistory" } & PriceHistoryView | { "type": "previewPrices" } & PricePreview | { "type": "priceFetchPlan" } & PriceFetchPlan | { "type": "tradePreview" } & TradePreviewView | { "type": "tradeDraft" } & TradeDraftView | { "type": "holdings" } & HoldingsView | { "type": "lots" } & LotsView | { "type": "investmentSettings" } & InvestmentSettingsView | { "type": "investments" } & InvestmentsView | { "type": "securityPage" } & SecurityPageView | { "type": "performance" } & PerformanceView | { "type": "investmentReport" } & InvestmentReportView | { "type": "business" } & BusinessView | { "type": "contacts" } & ContactsView | { "type": "contact" } & ContactView | { "type": "terms" } & TermsListView | { "type": "taxCodes" } & TaxCodesView | { "type": "taxPacks" } & TaxPacksView | { "type": "previewTaxRates" } & TaxRatePreview | { "type": "series" } & SeriesListView | { "type": "invoices" } & InvoicesView | { "type": "invoice" } & InvoicePage | { "type": "invoicePreview" } & IssuePreview | { "type": "invoiceFile" } & InvoiceFileView | { "type": "template" } & TemplateView | { "type": "openItems" } & OpenItemsView | { "type": "paymentDraft" } & PaymentDraftView | { "type": "ageing" } & AgeingView | { "type": "contactPage" } & ContactPageView | { "type": "payments" } & PaymentsView | { "type": "jobs" } & JobsView | { "type": "job" } & JobPage | { "type": "costsToCharge" } & CostsView | { "type": "businessReport" } & BusinessReportView | { "type": "reminders" } & RemindersView | { "type": "statementLetter" } & InvoiceFileView | { "type": "reminderLetter" } & InvoiceFileView;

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
ignored: Array<string>, 
/**
 * How many lines from this account's bank statements wait in the inbox.
 */
waiting: number, 
/**
 * Whether the accounts below it are shown with it.
 */
subaccounts: boolean, 
/**
 * The accounts its transactions must also touch, when asked for.
 */
with: Array<AccountRef>, 
/**
 * Where another currency was asked for and the account, or one below it shown with it,
 * holds another commodity: what the rows come to in it.
 */
converted: RegisterConverted | null, 
/**
 * Whether the account is receivable or payable, so that its rows say who each is with
 * and what is still open on it.
 */
business: boolean, };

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
simple: boolean, 
/**
 * How many documents are linked to it.
 */
documents: number, 
/**
 * With the accounts below shown too, the account the row belongs to.
 */
account: OtherAccount | null, 
/**
 * The commodity its amount is in, where that is not the register's.
 */
commodity: CommodityView | null, 
/**
 * For an account holding a security: what the shares were worth, in the transaction's
 * currency, debits positive.
 */
value: string | null, valueCurrency: CommodityView | null, 
/**
 * For an account holding a security: the price of one share, as the trade gave it, or
 * else the value over the shares.
 */
price: string | null, 
/**
 * For an account holding a security: what kind of trade the transaction was entered or
 * marked as.
 */
trade: TradeKind | null, 
/**
 * Whether it was marked as that trade after being typed or brought in, rather than entered
 * as one: it opens as a transaction, not as a trade.
 */
marked: boolean, 
/**
 * Where another currency was asked for: what the transaction did to the account in it,
 * converted on its own date, debits positive. `None` where there was no rate, or nothing
 * was asked.
 */
converted: string | null, 
/**
 * The posted document that holds the transaction, which then changes only through it.
 */
held: HeldBy | null, 
/**
 * Who the transaction is with, by id, where it is with a contact.
 */
contact: string | null, contactName: string, 
/**
 * In a receivable or payable account: what is still open on the row, the way the
 * account is owed, as decimal text.
 */
open: string | null, };

export type RegisterConverted = { currency: CommodityView, 
/**
 * The rows the filter keeps, each converted on its own date, added up and signed the way
 * a person reads the account: what a report's figure over their dates shows. `None` where
 * a row had no rate.
 */
sum: string | null, 
/**
 * The account's balance at the end of `on`, with the accounts below it where they are
 * shown, at the price and rate that day, signed the way a person reads it: what a report's
 * balance on that day shows. `None` where there is no price or rate so early.
 */
balance: string | null, on: string, 
/**
 * The first date that had no rate or price, where any did not.
 */
missing: string | null, };

export type OtherSide = { "type": "account" } & OtherAccount | { "type": "split" } & SplitCount | { "type": "none" };

export type OtherAccount = { id: string, path: string, };

export type SplitCount = { count: number, };

export type ReconcileState = "unreconciled" | "cleared" | "reconciled";

export type TransactionView = { id: string, date: string, number: string | null, description: string, notes: string, currency: CommodityView, enteredAt: string, splits: Array<SplitView>, 
/**
 * Whether every split is in the transaction's currency.
 */
simple: boolean, 
/**
 * The documents linked to it, in the order they were linked.
 */
documents: Array<DocumentSummary>, 
/**
 * What kind of trade it was entered or marked as.
 */
trade: TradeKind | null, 
/**
 * Whether it was marked as that trade after being typed or brought in: only then can
 * marking change what it was.
 */
marked: boolean, 
/**
 * The posted document that holds it, which it then changes only through.
 */
held: HeldBy | null, 
/**
 * Who it is with.
 */
contact: ContactSummary | null, };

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

export type TransactionChange = { "type": "created" } | { "type": "deleted" } | { "type": "field" } & FieldChange | { "type": "splitAdded" } & SplitChange | { "type": "splitRemoved" } & SplitChange | { "type": "splitChanged" } & SplitFieldChange | { "type": "documentLinked" } & DocumentChangeRef | { "type": "documentUnlinked" } & DocumentChangeRef;

export type FieldChange = { 
/**
 * For a transaction: `date`, `number`, `description`, `notes` or `currency`. For a
 * document: `kind`, `state`, `title`, `issuedOn`, `dueOn`, `supplier`, `number`,
 * `currency`, `total`, `tax`, `notes` or `supersededBy`.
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

export type DocumentChangeRef = { id: string, 
/**
 * Its title, or its file's name; empty if it is no longer in the book.
 */
title: string, };

export type BookView = { id: string, name: string, baseCurrency: CommodityView, 
/**
 * The book's folder, or `null` for a book held in memory.
 */
path: string | null, schemaVersion: number, accountCount: number, transactionCount: number, createdAt: string, undo: UndoState, 
/**
 * How many lines from bank statements wait in the inbox.
 */
waitingLines: number, 
/**
 * How many dates of schedules that ask first are due, today by the computer's clock.
 */
dueSchedules: number, 
/**
 * How many dates of schedules entered without asking are due, and so would be entered
 * when the book opens.
 */
dueAutomatic: number, 
/**
 * How many documents wait to be reviewed.
 */
documentsToReview: number, };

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
path: string, code: string | null, kind: AccountKind, commodity: CommodityView, placeholder: boolean, 
/**
 * Whether it is closed.
 */
hidden: boolean, 
/**
 * Whether a list of accounts shows it: an open one, or a closed one that still holds
 * something or has such a one inside it, since the figures would not add up without it.
 */
listed: boolean, 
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
total: string | null, 
/**
 * Where it, or an account below it, holds another commodity than the book's: its balance
 * with every sub-account in the book's currency, at today's prices and rates, signed as
 * `balance` is. `null` where nothing needs converting, or a price or rate is missing.
 */
worth: string | null, };

export type AccountRef = { 
/**
 * Its id. One a command is still to make has none yet: its path stands here, which names it
 * to the engine as an id does.
 */
id: string, path: string, kind: AccountKind, commodity: CommodityView, };

export type AccountUsesView = { id: string, path: string, 
/**
 * A line about what it is for.
 */
description: string, notes: string, 
/**
 * Everything that uses it. While there is anything, it cannot be deleted.
 */
uses: Array<AccountUseCount>, 
/**
 * What it still holds or owes and must first be rid of to be closed, as a person reads it,
 * or `null` where that is nothing. What an income or expense account comes to does not
 * keep it open.
 */
holds: string | null, 
/**
 * What else keeps it from being closed: whatever may still post to it by itself, or waits to.
 */
blocks: Array<AccountUseCount>, 
/**
 * Whether its type and its currency must stay as they are.
 */
fixed: boolean, 
/**
 * Whether it can be made to only group others, or does already.
 */
canGroup: boolean, 
/**
 * The saved reports that find it by its name, which another name may keep from them.
 */
reports: Array<ReportNaming>, };

export type AccountUseCount = { kind: AccountUse, count: number, };

export type AccountUse = "transactions" | "accounts" | "statements" | "lines" | "reconciliations" | "rules" | "schedules" | "budgets" | "documents" | "contacts" | "tax_rates" | "business" | "reports";

export type ReportNaming = { id: string, name: string, terms: Array<NameTerm>, };

export type NameTerm = { text: string, 
/**
 * Whether it must be the whole path, or the whole of its last names, rather than found
 * anywhere in it.
 */
whole: boolean, };

export type DayRateQuery = { 
/**
 * The currency's code.
 */
currency: string, 
/**
 * The day, as `YYYY-MM-DD`.
 */
date: string, };

export type DayRateView = { 
/**
 * What one unit of the currency was worth in the book's own, as decimal text, or `null`
 * where the price list has nothing to go by.
 */
rate: string | null, };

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
 * How many asset and liability accounts with a balance hold some other commodity with no
 * price or rate to convert by, and so are left out of these figures.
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
message: string, 
/**
 * What it is about, by name, as far as the book can still say: a transaction's `date` and
 * `description`, the `account`, the amounts `kept` and `actual`, a document's `title`.
 */
details: { [key in string]: string }, };

export type BookCheckView = { healthy: boolean, 
/**
 * How many transactions and documents there were to check.
 */
transactions: number, documents: number, 
/**
 * What is wrong, each kind of problem once.
 */
problems: Array<ProblemGroup>, };

export type ProblemGroup = { code: string, count: number, 
/**
 * The first of them. There may be many more.
 */
examples: Array<ProblemExample>, };

export type ProblemExample = { 
/**
 * An English description, for logs and as a fallback.
 */
message: string, 
/**
 * As [`ProblemView::details`].
 */
details: { [key in string]: string }, };

export type Progress = { done: number, all: number, };

export type BookPlaceView = { folder: string, 
/**
 * The book itself, without its documents or its copies.
 */
kilobytes: number, documents: number, documentsKilobytes: number, };

export type PlaceKind = "fine" | "synced" | "network" | "reserved";

export type PlaceView = { folder: string, kind: PlaceKind, 
/**
 * The service that keeps it in the cloud, by the name people know it by. `null` if it is not
 * synced, or if that is not known.
 */
service: string | null, };

export type BookWhereaboutsView = { place: PlaceView, 
/**
 * Whether somebody said that it is to stay there all the same.
 */
stays: boolean, };

export type RecentBookView = { 
/**
 * What it is asked for by.
 */
key: string, name: string, folder: string, 
/**
 * Whether the disk it was on is not there now.
 */
away: boolean, };

export type MovedBookView = { session: Session, 
/**
 * Where it is now.
 */
folder: string, 
/**
 * How many of its documents came with it. Each was checked by its hash.
 */
documents: number, 
/**
 * How many could not, as their files were missing before.
 */
missing: number, 
/**
 * How many of those that came were damaged before. They are as they were.
 */
damaged: number, old: OldFolderView, };

export type OldFolderView = { kind: OldFolderKind, 
/**
 * The folder, or the book's file in it, by the name it has now.
 */
path: string, };

export type OldFolderKind = "renamed" | "shared" | "held" | "as_it_was";

export type ExportedView = { 
/**
 * The new folder.
 */
folder: string, 
/**
 * When the book was as it is there.
 */
at: string, transactions: number, 
/**
 * How many documents' files are in it.
 */
documents: number, 
/**
 * How many are not, as they were missing from the book's own folder. The note in the new one
 * names them.
 */
missing: number, 
/**
 * How many of those in it were damaged before. They are as they were.
 */
damaged: number, };

export type BackupReason = "daily" | "upgrade" | "asked" | "going_back";

export type BackupView = { 
/**
 * What it is asked for by.
 */
name: string, madeAt: string, reason: BackupReason, kilobytes: number, 
/**
 * Whether it can be read. One that cannot is not gone back to.
 */
readable: boolean, transactions: number | null, 
/**
 * When the last change in it was made.
 */
lastChangeAt: string | null, 
/**
 * Whether nothing was changed in the book since.
 */
unchangedSince: boolean, 
/**
 * Whether it holds just what the book holds now. One from before an update does not, even if
 * nothing was changed since: the book has been brought up to date.
 */
asNow: boolean, 
/**
 * Whether an earlier version of the app wrote it, so that it is upgraded once gone back to.
 */
olderVersion: boolean, };

export type BackupsView = { 
/**
 * The folder they are in, inside the book's own.
 */
folder: string, 
/**
 * Latest first.
 */
copies: Array<BackupView>, 
/**
 * The room they take together.
 */
kilobytes: number, 
/**
 * Why the last try to make a copy failed: `full`, `denied`, `damaged`, `in_use`, `missing`
 * or `other`. `null` if it did not.
 */
failing: string | null, secondPlace: SecondPlaceView | null, 
/**
 * What the Overview should say about all this, if anything.
 */
attention: BackupAttention | null, };

export type SecondPlaceView = { 
/**
 * The folder the person chose, and the book's own in it.
 */
folder: string, bookFolder: string, 
/**
 * When it last had everything. `null` if it never did yet.
 */
reachedAt: string | null, 
/**
 * Why the last try did not get so far, as [`BackupsView::failing`] has it.
 */
trouble: string | null, 
/**
 * Whether something is being brought there now.
 */
busy: boolean, };

export type BackupAttentionKind = "not_copied" | "place_not_reached";

export type BackupAttention = { kind: BackupAttentionKind, folder: string, 
/**
 * When it last went well. `null` if it never did.
 */
since: string | null, 
/**
 * Why it does not, as [`BackupsView::failing`] has it.
 */
reason: string, };

export type GoneBackView = { session: Session, 
/**
 * The copy that the book as it was until now has become.
 */
kept: BackupView | null, 
/**
 * Where the files of the book are that was there until now, if it was damaged.
 */
aside: string | null, 
/**
 * The documents it names again whose files were removed for good since.
 */
missing: Array<MissingDocument>, 
/**
 * How many documents were added since. The book no longer knows them, and their files are
 * still in its folder.
 */
loose: number, };

export type MissingDocument = { 
/**
 * Empty where it was never given one.
 */
title: string, fileName: string, };

export type FoundBackups = { 
/**
 * The folder that was looked in.
 */
folder: string, books: Array<FoundBook>, };

export type FoundBook = { 
/**
 * The folder with its copies, by which they are asked for.
 */
folder: string, name: string, 
/**
 * How many documents' files are there too.
 */
documents: number, 
/**
 * Latest first.
 */
copies: Array<BackupView>, };

export type BringBackRequest = { 
/**
 * As [`FoundBook::folder`].
 */
folder: string, 
/**
 * As [`BackupView::name`].
 */
name: string, };

export type BroughtBackView = { session: Session, 
/**
 * The folder the book is in now, and how many documents came with it.
 */
folder: string, documents: number, 
/**
 * The documents it names whose files were not there.
 */
missing: Array<MissingDocument>, };

export type BookTrouble = { folder: string, 
/**
 * The book's name as its copies have it, or its folder's.
 */
name: string, 
/**
 * Whether there is no book at that place at all. It may be on a disk that is not there now.
 */
gone: boolean, error: ErrorReport, 
/**
 * The copies in its own folder, latest first.
 */
copies: Array<BackupView>, 
/**
 * The folder in its second place, where that can be reached and has copies.
 */
secondPlace: string | null, };

export type InterfaceSettings = { 
/**
 * How large words are, in per cent: 100, 110, 125, 150 or 175.
 */
textSize: number, };

export type UpdatesView = { 
/**
 * The version that is running.
 */
version: string, 
/**
 * Whether Grev may look for new versions by itself, or `null` until somebody has said.
 */
allowed: boolean | null, 
/**
 * When the list of versions was last read, or `null` if it never was.
 */
lookedAt: string | null, 
/**
 * A version that came out after the one that is running, if one was found.
 */
offer: UpdateOffer | null, };

export type UpdateOffer = { version: string, 
/**
 * The day it came out, where the person is.
 */
date: string | null, 
/**
 * What changed in it, in the words of whoever released it: lines of plain text, some of them
 * points of a list.
 */
notes: string, 
/**
 * Somebody said "Not today" to it today.
 */
putOff: boolean, };

export type Session = { 
/**
 * The open book, or `null` when the interface should offer to open or create one.
 */
book: BookView | null, 
/**
 * The book that should have opened and did not, if there is one.
 */
trouble?: BookTrouble, };

export type NewBookRequest = { name: string, 
/**
 * The ISO code of the currency the book is kept in.
 */
currency: string, 
/**
 * The accounts it begins with, by the id of a [`ChartChoice`]. Leave out for none.
 */
chart?: string, };

export type CurrencyChoice = { code: string, 
/**
 * An English name. The interface shows its own localised name where it has one.
 */
name: string, scale: number, };

export type ChartChoice = { 
/**
 * Such as `household` or `business`. The interface has the words for each.
 */
id: string, 
/**
 * Its accounts, each before those inside it.
 */
accounts: Array<ChartAccountView>, };

export type ChartAccountView = { name: string, kind: AccountKind, 
/**
 * 0 at the top level.
 */
depth: number, 
/**
 * Whether it only groups others.
 */
placeholder: boolean, };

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
 * Scheduled transactions brought across, to repeat as they did.
 */
schedules: number, 
/**
 * Budgets brought across.
 */
budgets: number, 
/**
 * Prices and exchange rates brought across from the price database.
 */
prices: number, 
/**
 * GnuCash's lots, brought across as the lots each sale took.
 */
lots: number, 
/**
 * Customers, vendors and employees brought across as contacts.
 */
contacts: number, 
/**
 * Invoices, bills, vouchers and credit notes brought across, posted or not.
 */
invoices: number, 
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

export type ImportFileView = { 
/**
 * What it is asked for by.
 */
path: string, name: string, };

export type ImportOutcome = { session: Session, report: ImportReport, };

export type StatementFile = { 
/**
 * The file's name: kept with the statement, and a hint to its form.
 */
fileName: string, 
/**
 * The file's bytes, in base64.
 */
content: string, };

export type StatementReading = { 
/**
 * For a CSV file, a saved layout to read it with.
 */
layoutId?: string, 
/**
 * For a CSV file, a layout as the person set it out. Given with `layoutId`, it is
 * that saved layout as changed. With neither, a saved layout that recognises the file
 * is used, or one is proposed.
 */
layout?: CsvLayoutView, 
/**
 * For a QIF file whose dates could be read day first or month first, which.
 */
dateOrder?: DateOrder, 
/**
 * The order the person writes dates in, for a file that leaves it open.
 */
usualDateOrder?: DateOrder, 
/**
 * For a file holding several accounts' statements, which one, counting from 0.
 */
part: number, };

export type PreviewStatement = { file: StatementFile, reading: StatementReading, 
/**
 * The account to bring the lines into, by id or path. Leave out to have one proposed.
 */
account?: string, };

export type ImportStatement = { file: StatementFile, reading: StatementReading, 
/**
 * The account to bring the lines into, by id or path.
 */
account: string, };

export type ImportedStatement = { 
/**
 * The statement, or `null` when this very file was imported before and nothing new
 * came of it.
 */
id: string | null, 
/**
 * New lines, now waiting in the inbox.
 */
added: number, 
/**
 * Lines the book already had.
 */
alreadyImported: number, 
/**
 * Lines that could not be read, or that have more decimal places than the account.
 */
unreadable: number, 
/**
 * Whether the file was kept now with a statement imported before documents arrived.
 */
kept: boolean, };

export type StatementFormat = "ofx" | "qif" | "csv" | "camt" | "mt940";

export type DateOrder = "ymd" | "dmy" | "mdy";

export type DecimalMark = "point" | "comma";

export type CsvLayoutView = { version: number, 
/**
 * A text encoding's label, such as `windows-1252`, or empty to work it out.
 */
encoding: string, 
/**
 * What separates the columns: `,`, `;`, a tab or `|`.
 */
delimiter: string, 
/**
 * Lines before the first row.
 */
skip: number, 
/**
 * Whether the first row names the columns.
 */
header: boolean, date: number | null, dateOrder: DateOrder, amount: AmountColumns, decimal: DecimalMark, 
/**
 * Whether charges are written as positive figures.
 */
negate: boolean, payee: Array<number>, memo: Array<number>, number: number | null, reference: number | null, balance: number | null, };

export type AmountColumns = { "type": "missing" } | { "type": "signed" } & SignedAmount | { "type": "inOut" } & InOutAmounts | { "type": "marked" } & MarkedAmounts;

export type SignedAmount = { column: number, };

export type InOutAmounts = { moneyIn: number, moneyOut: number, };

export type MarkedAmounts = { column: number, marker: number, 
/**
 * The marker values, such as `D` or `Debit`, that mean money out.
 */
out: Array<string>, };

export type StatementPreview = { format: StatementFormat, 
/**
 * How the bank names the account.
 */
bankAccount: string | null, currency: string | null, startsOn: string | null, endsOn: string | null, 
/**
 * Balances the file states, as the account holder sees them, in the account's
 * commodity when there is one.
 */
opening: StatedBalance | null, closing: StatedBalance | null, 
/**
 * The account the lines would come into: the one asked for, or else the one this bank
 * account, or this CSV layout, went to last time.
 */
account: AccountRef | null, 
/**
 * The first lines, as they would come in.
 */
lines: Array<PreviewLine>, newLines: number, alreadyImported: number, unreadable: number, problems: Array<LineProblemView>, 
/**
 * Lines left out on purpose, counted.
 */
notes: Array<StatementNote>, 
/**
 * When the file holds several accounts' statements, each of them.
 */
parts: Array<StatementPart>, 
/**
 * For a file whose dates could be read day first or month first, how they were read.
 */
dateOrder: DateChoice | null, csv: CsvPreview | null, 
/**
 * When this very file was imported before.
 */
importedBefore: ImportedBefore | null, 
/**
 * Set when the file is in another currency than the account.
 */
currencyMismatch: CurrencyMismatch | null, };

export type StatedBalance = { amount: string, date: string | null, };

export type PreviewLine = { 
/**
 * Which entry of the file it is, counting from 1.
 */
entry: number, date: string, payee: string, memo: string, 
/**
 * Money in positive.
 */
amount: string, status: PreviewStatus, };

export type PreviewStatus = "new" | "already_imported" | "too_precise";

export type LineProblemView = { entry: number, 
/**
 * `statement.line_date` or `statement.line_amount`.
 */
code: string, 
/**
 * What was written where the date or amount should be.
 */
text: string, };

export type StatementNote = { 
/**
 * Such as `statement.pending_left_out`.
 */
code: string, count: number, };

export type StatementPart = { bankAccount: string | null, currency: string | null, lines: number, };

export type DateChoice = { order: DateOrder, 
/**
 * False when the dates could be read either way and this order was a guess.
 */
certain: boolean, };

export type CsvPreview = { layout: CsvLayoutView, 
/**
 * Whether the layout says where the dates and amounts are.
 */
complete: boolean, 
/**
 * The column names, or nothing when the file has no header row.
 */
header: Array<string>, 
/**
 * The first rows as written.
 */
rows: Array<Array<string>>, columns: number, total: number, 
/**
 * The header row as a saved layout recognises it. Saved with a new layout.
 */
signature: string, 
/**
 * The saved layout it was read with, if any.
 */
saved: SavedLayoutRef | null, };

export type SavedLayoutRef = { id: string, name: string, };

export type ImportedBefore = { at: string, account: AccountRef, };

export type CurrencyMismatch = { 
/**
 * The file's currency code.
 */
file: string, 
/**
 * The account's commodity code.
 */
account: string, };

export type SaveCsvLayout = { 
/**
 * The layout to change. Leave out for a new one.
 */
id?: string, name: string, 
/**
 * The header row it recognises, as a preview gives it in `signature`.
 */
signature: string, layout: CsvLayoutView, };

export type LayoutRef = { id: string, };

export type StatementsView = { statements: Array<StatementView>, layouts: Array<SavedLayoutView>, };

export type ReportView = { report: string, measure: ReportMeasure, layout: ReportLayout, 
/**
 * The dates it covers: from (left out for a balance) and to.
 */
from: string | null, to: string, today: string, 
/**
 * The month and day the financial year starts on, as MM-DD.
 */
yearStart: string, 
/**
 * Every figure is in this currency, accounts in others converted into it, except an
 * account left out for want of a rate, which is shown in its own.
 */
currency: CommodityView, 
/**
 * Every currency the book keeps, which the report can be shown in: the report's first.
 */
currencies: Array<CommodityView>, columns: Array<ReportColumn>, 
/**
 * Sections, accounts, lines and totals, in order.
 */
rows: Array<ReportRow>, 
/**
 * The headline figures.
 */
tiles: Array<ReportTile>, notes: ReportNotes, 
/**
 * The filter as applied.
 */
filter: string, 
/**
 * For the cash flow: the accounts counted as cash.
 */
cash: Array<AccountRef>, 
/**
 * For the budget report: the budget shown, and every budget to choose from.
 */
budget: BudgetSummary | null, budgets: Array<BudgetSummary>, 
/**
 * For the sales tax summary: the accounts each role counted.
 */
taxAccounts: TaxAccounts | null, 
/**
 * For tax lines: each line, with the accounts it adds up.
 */
taxLines: Array<TaxLineView>, };

export type BalanceCheck = { book: string, agrees: boolean, };

export type SavedLayoutView = { id: string, name: string, 
/**
 * The column names it recognises a file by.
 */
columns: Array<string>, layout: CsvLayoutView, 
/**
 * How many statements have been read with it.
 */
used: number, };

export type InboxShow = "all" | "ready" | "check" | "choose" | "duplicates" | "dismissed";

export type InboxQuery = { 
/**
 * Only lines in this account, by id or path. Leave out for every account.
 */
account?: string, show: InboxShow, 
/**
 * Which lines to list, in the filter language. `account:` looks at the proposed
 * account.
 */
filter: string, offset: number, 
/**
 * At most 1,000.
 */
limit: number, };

export type InboxView = { 
/**
 * How many lines wait in the accounts asked about.
 */
totalCount: number, 
/**
 * How many of those the choice of lines and the filter keep.
 */
matchCount: number, offset: number, rows: Array<InboxRow>, 
/**
 * How many waiting lines there are of each kind, in the accounts asked about.
 */
ready: number, check: number, choose: number, duplicates: number, dismissed: number, 
/**
 * Every account with lines waiting, and how many.
 */
accounts: Array<InboxAccount>, 
/**
 * Filter terms that could not be understood, and so were left out.
 */
ignored: Array<string>, 
/**
 * Statements whose lines have all been dealt with, ready to reconcile against: the
 * latest for each account, in the accounts asked about.
 */
reconcile: Array<StatementToReconcile>, };

export type InboxAccount = { account: AccountRef, waiting: number, };

export type InboxRow = { lineId: string, 
/**
 * Its position among those the filter keeps, counting from 0.
 */
index: number, 
/**
 * The account whose statement it is on.
 */
account: AccountRef, date: string, payee: string, memo: string, number: string | null, 
/**
 * In the account's commodity: money into the account positive.
 */
amount: string, 
/**
 * What the transaction will be called.
 */
description: string, state: LineState, level: ProposalLevel, proposal: Proposal, };

export type LineState = "waiting" | "entered" | "matched" | "dismissed";

export type ProposalLevel = "ready" | "check" | "choose" | "duplicate";

export type Proposal = { "type": "account" } & AccountProposal | { "type": "match" } & MatchProposal | { "type": "transfer" } & TransferProposal | { "type": "duplicate" } & DuplicateProposal | { "type": "payment" } & PaymentProposal | { "type": "nothing" };

export type AccountProposal = { account: AccountRef, source: ProposalSource, 
/**
 * From 0 to 100.
 */
confidence: number, 
/**
 * The rule's name, when a rule proposed it.
 */
rule: string | null, 
/**
 * How many earlier transactions it was learned from.
 */
examples: number, };

export type ProposalSource = "chosen" | "rule" | "learned" | "statement";

export type MatchProposal = { transactionId: string, date: string, description: string, confidence: number, };

export type TransferProposal = { 
/**
 * The line on the other account's statement.
 */
lineId: string, account: AccountRef, date: string, confidence: number, };

export type DuplicateProposal = { 
/**
 * The line it looks like.
 */
lineId: string, fileName: string, state: LineState, confidence: number, };

export type PaymentProposal = { 
/**
 * The contact, by id.
 */
contact: string, contactName: string, kind: PaymentKind, 
/**
 * The receivable or payable account it would go through.
 */
account: AccountRef, 
/**
 * What it would settle, in order.
 */
items: Array<PaymentProposalItem>, 
/**
 * What would wait on account, as decimal text in that account's currency.
 */
onAccount: string, 
/**
 * From 0 to 100: 75 or more only when the amount and a number the line gives agree.
 */
confidence: number, };

export type PaymentProposalItem = { transaction: string, 
/**
 * The document holding it, by id, where one does.
 */
invoice: string | null, kind: OpenItemKind, 
/**
 * Its number, which a payment it pays back may have none of; its day then tells it apart.
 */
number: string, date: string, 
/**
 * How much of it would be settled, as decimal text.
 */
amount: string, 
/**
 * Of that, the early-payment discount taken, as decimal text; empty for none.
 */
discount: string, };

export type LineQuery = { id: string, };

export type InboxLineView = { row: InboxRow, bankId: string | null, 
/**
 * The bank's code for the kind of entry.
 */
kind: string | null, valueDate: string | null, 
/**
 * A category the statement file named.
 */
hint: string | null, statementId: string, fileName: string, importedAt: string, 
/**
 * The account it would be entered with, were it not a match, transfer or duplicate.
 */
account: AccountProposal | null, 
/**
 * Transactions already in the book that it could be.
 */
candidates: Array<MatchProposal>, 
/**
 * The earlier transactions most like it, which the account was learned from.
 */
examples: Array<LearnedExample>, };

export type LearnedExample = { description: string, account: AccountRef, count: number, 
/**
 * The latest of them.
 */
date: string, };

export type ChooseForLine = { line: string, 
/**
 * The account to enter it with, by id or path. Leave out to go back to what the inbox
 * proposes.
 */
account?: string, 
/**
 * What to call the transaction. Leave out to keep the proposed wording.
 */
description?: string, };

export type EnterLines = { 
/**
 * The lines to enter.
 */
lines: Array<string>, 
/**
 * Enter every ready line as well, in `account` or in every account.
 */
ready: boolean, account?: string, };

export type MatchLine = { line: string, transaction: string, };

export type LineIds = { lines: Array<string>, };

export type RuleInput = { 
/**
 * A name to know it by. Leave empty to be known by its condition.
 */
name: string, 
/**
 * Which lines it applies to, in the filter language: words and "phrases" to find in
 * the payee, memo and number; `amount>`, `amount<` and `amount:`; `money:in` and
 * `money:out`.
 */
condition: string, 
/**
 * Only lines in this account, by id or path. Leave out for lines in any account.
 */
fromAccount?: string, 
/**
 * The account to file a matching line under.
 */
account: string, 
/**
 * What to call the transaction instead of the bank's wording.
 */
description?: string, enabled: boolean, };

export type EditRule = { id: string, rule: RuleInput, };

export type MoveRule = { id: string, 
/**
 * Its new place in the order, counting from 0.
 */
position: number, };

export type RuleRef = { id: string, };

export type RulesView = { 
/**
 * In the order they are tried.
 */
rules: Array<RuleView>, };

export type RuleView = { id: string, position: number, name: string, condition: string, fromAccount: AccountRef | null, account: AccountRef, description: string | null, enabled: boolean, 
/**
 * How many waiting lines its condition matches.
 */
waiting: number, };

export type TestRule = { condition: string, fromAccount?: string, };

export type RuleTestView = { 
/**
 * Waiting lines the condition matches.
 */
waiting: number, 
/**
 * Earlier transactions it matches.
 */
earlier: number, 
/**
 * A few of the waiting lines it matches, by payee.
 */
examples: Array<string>, 
/**
 * Terms that could not be understood.
 */
ignored: Array<string>, };

export type FinishReconciliation = { 
/**
 * The account, by id or path.
 */
account: string, 
/**
 * The date on the statement, as YYYY-MM-DD.
 */
statementDate: string, 
/**
 * The statement's closing balance, signed the way a person reads it.
 */
closing: string, 
/**
 * The splits the statement shows, by id.
 */
splits: Array<string>, 
/**
 * The imported statement it is done against.
 */
statement?: string, 
/**
 * Where to post what still differs. Leave out to finish only when nothing does.
 */
adjustment?: ReconcileAdjustment, };

export type ReconcileAdjustment = { 
/**
 * The account the difference goes to, by id or path.
 */
account: string, 
/**
 * What to call it. Leave out for the usual wording.
 */
description?: string, };

export type SaveReconciliation = { 
/**
 * The account, by id or path.
 */
account: string, 
/**
 * Splits to mark cleared, by id.
 */
cleared: Array<string>, 
/**
 * Splits to mark not cleared, by id.
 */
uncleared: Array<string>, };

export type ReconciliationRef = { id: string, };

export type ReconcileQuery = { 
/**
 * The account, by id or path.
 */
account: string, 
/**
 * An imported statement to reconcile against. Leave out for the latest one that can
 * be.
 */
statement?: string, };

export type ReconcileView = { account: AccountView, 
/**
 * What the splits reconciled so far add up to, signed the way a person reads it.
 */
opening: string, 
/**
 * Every split in the account not yet reconciled, oldest first.
 */
entries: Array<ReconcileEntry>, 
/**
 * The statement to reconcile against: the one asked for, or else the latest imported
 * one that can be.
 */
statement: StatementToReconcile | null, 
/**
 * The latest reconciliation's statement date. The next cannot be dated before it.
 */
latestDate: string | null, 
/**
 * The account's reconciliations, latest first.
 */
reconciliations: Array<ReconciliationView>, };

export type ReconcileEntry = { splitId: string, transactionId: string, date: string, number: string | null, description: string, memo: string, 
/**
 * What it did to the account, in the account's commodity, debits positive.
 */
amount: string, cleared: boolean, };

export type StatementToReconcile = { id: string, account: AccountRef, fileName: string, 
/**
 * Its closing balance, signed the way a person reads it.
 */
closing: string, 
/**
 * The date of the closing balance.
 */
date: string, };

export type ReconciliationView = { id: string, statementDate: string, 
/**
 * The balances it went from and to, signed the way a person reads them.
 */
opening: string, closing: string, 
/**
 * How many splits it covered.
 */
splits: number, finishedAt: string, finishedBy: string, 
/**
 * The file of the statement it was done against.
 */
statementFile: string | null, 
/**
 * A split it covered has since been changed, deleted or taken out of reconciled, so it
 * no longer adds up.
 */
changed: boolean, 
/**
 * Whether it is the account's latest: the one that can be reopened.
 */
latest: boolean, 
/**
 * The bank's statement, kept as a document.
 */
document: DocumentSummary | null, };

export type Frequency = "once" | "daily" | "weekly" | "monthly" | "yearly";

export type WeekendRule = "keep" | "before" | "after";

export type ScheduleEntryKind = "automatic" | "ask";

export type RepeatView = { every: Frequency, 
/**
 * Every how many days, weeks, months or years. 1 for once.
 */
interval: number, 
/**
 * For something monthly, the day of the month, or `null` for the month's last day.
 */
monthDay: number | null, weekend: WeekendRule, 
/**
 * It ends after this many dates in all.
 */
times: number | null, 
/**
 * It ends with the last date on or before this one.
 */
endsOn: string | null, };

export type ScheduleInput = { description: string, number?: string, notes?: string, 
/**
 * The currency, by code. Leave out for the book's. Every account it posts to must
 * hold it.
 */
currency?: string, 
/**
 * Two or more, adding up to nothing.
 */
splits: Array<ScheduleSplitInput>, 
/**
 * The first date, as YYYY-MM-DD.
 */
startsOn: string, repeat: RepeatView, entry: ScheduleEntryKind, 
/**
 * How many days before its date each falls due.
 */
daysAhead: number, enabled: boolean, };

export type ScheduleSplitInput = { 
/**
 * The split being kept, when a schedule is changed.
 */
id?: string, 
/**
 * By id or path.
 */
account: string, 
/**
 * In the currency, debits positive.
 */
amount: string, memo?: string, };

export type EditSchedule = { id: string, schedule: ScheduleInput, };

export type ScheduleRef = { id: string, };

export type ScheduledDates = { items: Array<ScheduledDate>, };

export type ScheduledDate = { schedule: string, date: string, 
/**
 * To enter it with other amounts than the schedule's: one for each of its splits, in
 * their order, adding up to nothing.
 */
amounts?: Array<string>, };

export type ScheduleDay = { 
/**
 * Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
 */
today?: string, };

export type ScheduleDatesQuery = { startsOn: string, repeat: RepeatView, 
/**
 * How many dates, at most 24.
 */
count: number, 
/**
 * The schedule being changed, if any. The dates it has already entered or skipped are
 * left out, as saving the change would leave them out.
 */
schedule?: string, };

export type ScheduleDatesView = { dates: Array<string>, };

export type SchedulesView = { 
/**
 * The day it was worked out for.
 */
today: string, 
/**
 * Every schedule, by description.
 */
schedules: Array<ScheduleView>, 
/**
 * Every date due now, earliest first: on or before today, and its days ahead.
 */
due: Array<DueDate>, 
/**
 * How many dates fall in the 30 days after today that are not yet due.
 */
upcoming: number, 
/**
 * How many schedules are on and not yet ended.
 */
active: number, };

export type ScheduleView = { id: string, description: string, number: string | null, notes: string, currency: CommodityView, splits: Array<ScheduleSplitView>, startsOn: string, repeat: RepeatView, 
/**
 * The date it next falls on, or `null` once it has ended.
 */
next: string | null, 
/**
 * How many of its dates have been entered or skipped.
 */
done: number, 
/**
 * How many dates it has left, where it ends after a count.
 */
timesLeft: number | null, entry: ScheduleEntryKind, daysAhead: number, enabled: boolean, 
/**
 * What it moves: its debits added up, in the currency. For one that makes invoices, the
 * template's total.
 */
amount: string, 
/**
 * For a schedule that makes invoices rather than transactions: from which template, for
 * whom, and whether each is issued.
 */
invoice: ScheduleInvoice | null, };

export type ScheduleInvoice = { 
/**
 * The template, by id.
 */
template: string, contact: string, contactName: string, 
/**
 * Whether each invoice is issued at once, rather than left as a draft.
 */
issues: boolean, 
/**
 * The account for what is owed that the first of them to be issued would make, where the
 * book has none in their currency yet. It has no id, and is named by its path.
 */
makes: AccountRef | null, };

export type ScheduleSplitView = { id: string, account: AccountRef, 
/**
 * In the currency, debits positive.
 */
amount: string, memo: string, };

export type DueDate = { scheduleId: string, date: string, 
/**
 * Whether it is entered without asking.
 */
automatic: boolean, };

export type BudgetPeriodKind = "month" | "quarter" | "year";

export type BudgetSpan = "period" | "year";

export type BudgetFlow = "income" | "spending";

export type BudgetInput = { name: string, notes?: string, period: BudgetPeriodKind, 
/**
 * The first month, as YYYY-MM, or its first day, as YYYY-MM-01.
 */
startsOn: string, 
/**
 * How many periods, from 1 to 240.
 */
periods: number, 
/**
 * Begin with each income and expense account's average over the twelve months before
 * the first period, rounded to whole units. Only for a new budget.
 */
fromLastYear: boolean, };

export type EditBudget = { id: string, 
/**
 * What it plans for periods it no longer has goes.
 */
budget: BudgetInput, };

export type BudgetRef = { id: string, };

export type SetBudgetAmounts = { budget: string, 
/**
 * By id or path.
 */
account: string, 
/**
 * One for each of the budget's periods, in order, in the account's commodity and
 * signed as a person reads them: positive for income expected or spending planned.
 * Leave empty to take the account out of the budget.
 */
amounts: Array<string>, };

export type BudgetsView = { 
/**
 * By name.
 */
budgets: Array<BudgetSummary>, };

export type BudgetSummary = { id: string, name: string, notes: string, period: BudgetPeriodKind, 
/**
 * The first day of its first period.
 */
startsOn: string, periods: number, 
/**
 * The last day of its last period.
 */
endsOn: string, 
/**
 * How many accounts it plans for.
 */
lines: number, };

export type BudgetQuery = { id: string, 
/**
 * The period to show, counting from 0. Leave out for the one today falls in, or the
 * nearest to it.
 */
period?: number, span: BudgetSpan, 
/**
 * Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
 */
today?: string, };

export type BudgetView = { budget: BudgetSummary, 
/**
 * The day it was worked out for.
 */
today: string, 
/**
 * The period today falls in, where the budget covers today.
 */
current: number | null, span: BudgetSpan, 
/**
 * The periods shown, counting from 0: one, or every period of a year.
 */
first: number, last: number, 
/**
 * The first and last day they cover.
 */
from: string, to: string, baseCurrency: CommodityView, 
/**
 * Income and spending planned and actual, in the base currency, signed as a person
 * reads them.
 */
income: BudgetFigures, spending: BudgetFigures, 
/**
 * How many income and expense accounts hold another commodity, and so are left out of
 * those figures.
 */
leftOut: number, 
/**
 * Every account the budget plans for, and every income and expense account with
 * something in the dates shown, with the accounts above them. Parents before children.
 */
rows: Array<BudgetRowView>, };

export type BudgetFigures = { budget: string, actual: string, };

export type BudgetRowView = { account: AccountRef, 
/**
 * 0 for a top-level account.
 */
depth: number, 
/**
 * Whether rows for accounts below it follow.
 */
hasChildren: boolean, 
/**
 * Whether the budget plans for this account itself.
 */
planned: boolean, flow: BudgetFlow, 
/**
 * Planned and actual over the periods shown, with the rows below it, signed as a
 * person reads them. `null` where a row below holds another commodity, so that the
 * figures cannot simply be added.
 */
budget: string | null, actual: string | null, 
/**
 * Planned less actual.
 */
left: string | null, 
/**
 * What the budget plans for this account itself, for each of its periods, signed as
 * a person reads them. Empty where it plans nothing for it.
 */
amounts: Array<string>, };

export type SetYearStart = { 
/**
 * As MM-DD, the day at most the 28th.
 */
yearStart: string, };

export type ReportsView = { 
/**
 * The month and day the financial year starts on, as MM-DD.
 */
yearStart: string, 
/**
 * The statements, in the order they are listed.
 */
statements: Array<ReportEntry>, 
/**
 * The reports kept by name, by name.
 */
saved: Array<SavedReportEntry>, };

export type ReportEntry = { 
/**
 * The statement's code, such as `balance-sheet`, which the interface puts into words.
 */
id: string, measure: ReportMeasure, group: ReportGroup, };

export type ReportGroup = "statements" | "tax";

export type TaxLineInput = { name: string, accounts: Array<string>, };

export type TaxLineView = { name: string, accounts: Array<AccountRef>, };

export type TaxAccounts = { sales: Array<AccountRef>, purchases: Array<AccountRef>, tax: Array<AccountRef>, 
/**
 * Whether they were found from the book rather than chosen.
 */
found: boolean, };

export type ReportMeasure = "balance" | "flow";

export type ReportLayout = "tree" | "debit_credit" | "budget" | "lines";

export type DatePreset = "today" | "this_month" | "last_month" | "this_quarter" | "last_quarter" | "this_year" | "last_year" | "year_to_date" | "last_12_months";

export type ReportBy = "one" | "month" | "quarter" | "year";

export type ReportCompare = "nothing" | "previous" | "year";

export type ReportQuery = { 
/**
 * The statement's code, such as `balance-sheet`.
 */
report: string, 
/**
 * Dates by name. Leave out, with `from` and `to`, for this year's flows or today's
 * balances.
 */
preset?: DatePreset, 
/**
 * Dates given outright, as YYYY-MM-DD, in place of a preset. A balance needs only `to`.
 */
from?: string, to?: string, by: ReportBy, 
/**
 * Only with one column.
 */
compare: ReportCompare, 
/**
 * How many levels of accounts to show; deeper ones are counted in the one above. Leave
 * out for every level.
 */
depth?: number, 
/**
 * Whether accounts with nothing in any column are shown.
 */
zero: boolean, 
/**
 * In the register's filter language, applied to each account's transactions as its own
 * register would.
 */
filter: string, 
/**
 * For the cash flow: the accounts that count as cash, as references. Leave empty for
 * every asset account a statement was imported into or that was reconciled, or else
 * every asset account.
 */
cash: Array<string>, 
/**
 * For the budget report: which budget. Leave out for the one that covers today, or the
 * first.
 */
budget?: string, 
/**
 * For the sales tax summary: where sales are kept, each account with the accounts below
 * it, as references. Leave empty for the income accounts that the tax accounts'
 * transactions touch over the dates.
 */
sales: Array<string>, 
/**
 * Where purchases are kept, likewise. Leave empty for the expense accounts that the tax
 * accounts' transactions touch over the dates.
 */
purchases: Array<string>, 
/**
 * Where sales tax, VAT or GST is kept. Leave empty for the asset and liability accounts
 * named for it.
 */
tax: Array<string>, 
/**
 * For tax lines: each line by name, with the accounts it adds up.
 */
lines: Array<TaxLineInput>, 
/**
 * The currency figures are in, by code. Leave out for the book's. An account in another
 * commodity is converted into it: a balance at the price and rate on its date, what moved
 * on each transaction's own date.
 */
currency?: string, 
/**
 * Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
 */
today?: string, };

export type StatementView = { id: string, account: AccountRef, format: StatementFormat, fileName: string, startsOn: string | null, endsOn: string | null, 
/**
 * As the account holder sees them, in the account's commodity.
 */
opening: string | null, closing: string | null, closingDate: string | null, importedAt: string, waiting: number, entered: number, matched: number, dismissed: number, 
/**
 * Where the statement gives a closing balance: the book's own balance at that date,
 * and whether the two agree.
 */
balanceCheck: BalanceCheck | null, 
/**
 * Whether the account has been reconciled against it.
 */
reconciled: boolean, 
/**
 * Whether it can be reconciled against now: it gives a closing balance, has not been
 * reconciled against, and closes after the account's latest reconciliation.
 */
reconcilable: boolean, 
/**
 * The file as it was imported, kept as a document.
 */
document: DocumentSummary | null, };

export type ColumnKind = "period" | "total" | "compare" | "change" | "debit" | "credit" | "planned" | "actual" | "difference";

export type ReportColumn = { kind: ColumnKind, 
/**
 * The dates its figures cover. A balance is at the end of them.
 */
from: string, to: string, 
/**
 * The register's filter terms that keep the rows behind its figures, such as
 * `from:2026-01-01 to:2026-01-31`. Empty where its figures have no rows of their own.
 */
terms: string, 
/**
 * For a budget report, the period of the budget it belongs to, counting from 0.
 */
period: number | null, };

export type ReportRowKind = "section" | "account" | "line" | "total" | "check";

export type ReportRow = { kind: ReportRowKind, 
/**
 * The section's, line's or total's code, as the statement names it, which the interface
 * puts into words. For an account, its section's code.
 */
key: string, account: AccountRef | null, 
/**
 * 0 for the top level of a section.
 */
depth: number, 
/**
 * Whether rows for accounts below it follow.
 */
hasChildren: boolean, 
/**
 * One for each column, signed as the statement reads; `null` where there is nothing.
 */
figures: Array<string | null>, 
/**
 * Where the rows behind its figures are.
 */
drill: Drill | null, 
/**
 * How many accounts below it are left out of its figures, for want of a rate, or for
 * being in another commodity where nothing is converted.
 */
leftOut: number, 
/**
 * Whether the account holds another commodity and its figures were converted into the
 * report's currency. An account in another commodity that was not shows its own.
 */
converted: boolean, };

export type Drill = { "type": "register" } & RegisterDrill | { "type": "report" } & ReportDrill | { "type": "investments" };

export type RegisterDrill = { account: string, 
/**
 * Whether the accounts below it come too.
 */
subaccounts: boolean, 
/**
 * Only transactions that also touch one of these accounts, by id.
 */
with: Array<string>, };

export type ReportDrill = { report: string, 
/**
 * The first date it covers; the last is the column's.
 */
from: string, };

export type ReportTile = { 
/**
 * The code of the section or total it shows.
 */
key: string, figure: string, };

export type ReportNotes = { 
/**
 * Accounts left out of every total: for want of a rate or price, or for holding another
 * commodity where nothing is converted.
 */
leftOut: Array<LeftOut>, 
/**
 * The commodities converted into the report's currency, besides it.
 */
converted: Array<CommodityView>, 
/**
 * Whether closing entries fell in the dates and were left out.
 */
closingLeftOut: boolean, 
/**
 * Filter terms that could not be understood, and were left out.
 */
ignored: Array<string>, 
/**
 * Whether opening and closing cash are left out, as they are under a filter.
 */
cashLinesLeftOut: boolean, };

export type LeftOut = { commodity: CommodityView, accounts: number, 
/**
 * The first date that had no rate or price to convert by, where converting was tried.
 */
on: string | null, };

export type PrintedReport = { 
/**
 * What it is, such as "Balance sheet".
 */
title: string, 
/**
 * Lines under the title: the dates, the currency, the filter.
 */
lines: Array<string>, columns: Array<PrintedColumn>, rows: Array<PrintedRow>, 
/**
 * What the reader should know about the figures, a sentence each.
 */
notes: Array<string>, 
/**
 * Said at the foot of each page of a PDF, where `{page}` and `{pages}` become the page's
 * number and how many there are.
 */
footer: string, paper: Paper, };

export type PrintedColumn = { head: string, 
/**
 * A head over this column and those after it that share it, such as a budget's period
 * over what was planned, what happened and what is left.
 */
group: string | null, kind: PrintedColumnKind, };

export type PrintedColumnKind = "text" | "figure";

export type PrintedRow = { style: PrintedRowStyle, 
/**
 * How far down the tree of accounts it is, 0 at the top.
 */
depth: number, 
/**
 * For a row that is one account, its full path.
 */
account: string | null, 
/**
 * One for each column.
 */
cells: Array<PrintedCell>, };

export type PrintedRowStyle = "plain" | "section" | "group" | "line" | "total" | "check";

export type PrintedCell = { 
/**
 * As the reader reads it, such as "(1,234.56)", "14 Nov 2026" or "Balances".
 */
text: string, 
/**
 * Shown in the negative colour, as the screen shows it.
 */
negative: boolean, 
/**
 * A figure as the book keeps it, for a spreadsheet to hold as a number.
 */
amount: PrintedAmount | null, 
/**
 * A day as YYYY-MM-DD, for a spreadsheet to hold as a date.
 */
date: string | null, };

export type PrintedAmount = { 
/**
 * Decimal text, such as "-1234.56".
 */
value: string, 
/**
 * How many decimal places its commodity has.
 */
places: number, 
/**
 * The commodity's code, where it is not the report's own.
 */
unit: string | null, };

export type Paper = "a4" | "us_letter";

export type FileFormat = "csv" | "xlsx" | "pdf";

export type ReportFileQuery = { format: FileFormat, report: PrintedReport, };

export type ReportFileView = { mediaType: string, 
/**
 * The file's bytes, as base64.
 */
content: string, };

export type OverviewQuery = { 
/**
 * Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
 */
today?: string, };

export type OverviewView = { today: string, currency: CommodityView, 
/**
 * Net worth today: what the accounts that hold money own, less what they owe.
 */
netWorth: string, 
/**
 * Net worth on the day before the financial year began.
 */
netWorthBefore: string, 
/**
 * The day the financial year began.
 */
yearBegan: string, 
/**
 * This month so far, and last month whole.
 */
thisMonth: OverviewMonth, lastMonth: OverviewMonth, 
/**
 * What a budget covering today plans for this period's spending, and what is left.
 */
budget: OverviewBudget | null, 
/**
 * Net worth at the end of each of the last twelve months, the last on today.
 */
netWorthByMonth: Array<OverviewPoint>, 
/**
 * Income and spending in each of those months, oldest first, this one so far.
 */
months: Array<OverviewMonth>, 
/**
 * What was spent in each category this month so far, largest first. A category is an
 * account one level below the top of the spending accounts, with every account below
 * it. Only categories with spending are listed.
 */
categories: Array<OverviewCategory>, attention: OverviewAttention, 
/**
 * What the holdings are worth, where the book holds securities.
 */
investments: OverviewInvestments | null, 
/**
 * What the business is owed and owes, where the book has business.
 */
business: OverviewBusiness | null, 
/**
 * Accounts in other currencies, left out of every figure here until prices come.
 */
leftOut: Array<LeftOut>, };

export type OverviewPoint = { 
/**
 * The day, as YYYY-MM-DD.
 */
on: string, figure: string, };

export type OverviewMonth = { 
/**
 * The first day counted, and the last.
 */
from: string, to: string, 
/**
 * What was earned, and what was spent, each as a person reads it.
 */
income: string, spending: string, };

export type OverviewCategory = { account: AccountRef, figure: string, };

export type OverviewBudget = { id: string, name: string, 
/**
 * The budget's period that today falls in.
 */
from: string, to: string, 
/**
 * What it plans to spend over that period, what has been spent, and what is left.
 */
planned: string, spent: string, left: string, };

export type OverviewAttention = { 
/**
 * Lines from bank statements waiting in the inbox.
 */
waitingLines: number, 
/**
 * Documents waiting to be reviewed.
 */
documentsToReview: number, 
/**
 * Dates of schedules that are due and wait to be entered.
 */
dueSchedules: number, 
/**
 * The accounts the budget plans for whose spending this period is over its plan.
 */
overBudget: Array<OverBudget>, 
/**
 * Things on the Investments screen that need looking at: prices missing or old, and the
 * like.
 */
investments: number, 
/**
 * Invoices past due with something still to be paid, in any currency.
 */
overdueInvoices: number, 
/**
 * Bills with something still to pay that fall due within seven days, or are overdue.
 */
billsDue: number, 
/**
 * Documents waiting as drafts, as the Sales tab and the Purchases tab each count theirs.
 */
salesDrafts: number, purchaseDrafts: number, 
/**
 * Payments and refunds with something not yet set against anything.
 */
unallocatedPayments: number, };

export type OverBudget = { account: AccountRef, planned: string, spent: string, };

export type ExploreMeasure = "total" | "money_in" | "money_out" | "transactions" | "average";

export type ExploreQuery = { 
/**
 * What each row is, outermost first: one or two of `account` (each account itself),
 * `account:1`, `account:2` and `account:3` (accounts counted at that level of the
 * tree), `other` (the other account), `description`, `year`, `quarter`, `month`, `state`,
 * `document` (whether one is linked) and `contact` (whom the transaction is with).
 */
rows: Array<string>, 
/**
 * What each column is, one of the same. Leave out for a single column.
 */
columns?: string, measure: ExploreMeasure, 
/**
 * The accounts explored, each with every account below it, by id or by path. Leave empty
 * for every account.
 */
accounts: Array<string>, 
/**
 * Dates by name. Leave out, with `from` and `to`, for this financial year.
 */
preset?: DatePreset, 
/**
 * Dates given outright, as YYYY-MM-DD, in place of a preset.
 */
from?: string, to?: string, 
/**
 * In the register's filter language, applied to each entry as its account's register
 * would apply it.
 */
filter: string, 
/**
 * The currency the figures are in, by code. Leave out for the book's. An entry in another
 * commodity is converted into it on its own date, as a report converts it.
 */
currency?: string, 
/**
 * Whether each entry stays in its own currency: then only those in `currency` are counted,
 * and the rest left out. A security's shares are always counted this way.
 */
own: boolean, 
/**
 * Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
 */
today?: string, };

export type ExploreView = { from: string, to: string, today: string, 
/**
 * The month and day the financial year starts on, as MM-DD.
 */
yearStart: string, 
/**
 * What each row is, as understood.
 */
rows: Array<string>, columns: string | null, measure: ExploreMeasure, 
/**
 * The accounts explored, each with the accounts below it; empty for every account.
 */
accounts: Array<AccountRef>, currency: CommodityView, 
/**
 * Whether each entry stayed in its own currency, only those in `currency` counted;
 * otherwise every entry was converted into it.
 */
own: boolean, 
/**
 * Every currency the explored accounts hold, the book's first.
 */
currencies: Array<CommodityView>, 
/**
 * The filter as applied.
 */
filter: string, 
/**
 * The register's filter terms every figure's rows share: the dates, and `closing:no` where
 * closing entries were left out.
 */
terms: string, 
/**
 * The measure's own term, such as `money:in`; empty for none.
 */
measureTerms: string, 
/**
 * Where a figure's rows are when its row and column name no account: the account
 * explored, with the accounts below it, if just one was.
 */
register: RegisterDrill | null, 
/**
 * The columns, left to right. Where there are any, a total follows them.
 */
heads: Array<ExploreKey>, lines: Array<ExploreLine>, 
/**
 * For each column, then for all of them.
 */
totals: Array<string | null>, notes: ExploreNotes, };

export type ExploreLine = { 
/**
 * One for each of the rows' dimensions.
 */
keys: Array<ExploreKey>, 
/**
 * One for each column, then the row's total where there are columns; `null` where it has
 * nothing.
 */
figures: Array<string | null>, };

export type ExploreKey = { value: ExploreValue, 
/**
 * The register's filter terms that keep its entries, such as `state:cleared`; empty for
 * none.
 */
terms: string, 
/**
 * Accounts its entries' transactions must also touch, by id.
 */
with: Array<string>, 
/**
 * The register its entries are in, where it names one.
 */
register: RegisterDrill | null, 
/**
 * Whether its entries can be opened. The rest put together, and entries that touch no
 * other account, cannot.
 */
opens: boolean, };

export type ExploreValue = { "type": "account" } & ExploreAccount | { "type": "other" } & AccountRef | { "type": "several" } | { "type": "noOther" } | { "type": "description" } & ExploreDescription | { "type": "period" } & ExplorePeriod | { "type": "state" } & ExploreState | { "type": "document" } & ExploreDocument | { "type": "contact" } & ContactLink | { "type": "noContact" } | { "type": "rest" } & Counted;

export type ExploreAccount = { account: AccountRef, subaccounts: boolean, };

export type ExploreDescription = { 
/**
 * As the first of its transactions has it.
 */
text: string, };

export type ExplorePeriod = { from: string, to: string, };

export type ExploreState = { state: ReconcileState, };

export type ExploreDocument = { linked: boolean, };

export type ExploreNotes = { 
/**
 * How many entries the figures count.
 */
entries: number, 
/**
 * Entries in other currencies than the figures', which none includes: where each stays in
 * its own, or for want of a rate to convert by.
 */
leftOut: Array<EntriesLeftOut>, 
/**
 * The commodities converted into the figures' currency, besides it.
 */
converted: Array<CommodityView>, 
/**
 * How many closing entries fell in the dates and were left out.
 */
closingLeftOut: number, 
/**
 * Filter terms that could not be understood, and were left out.
 */
ignored: Array<string>, 
/**
 * How many groups of rows, and of columns, were put together as the rest.
 */
rowsTogether: number, columnsTogether: number, };

export type EntriesLeftOut = { commodity: CommodityView, entries: number, 
/**
 * The first date that had no rate to convert by, where converting was tried.
 */
on: string | null, };

export type SavedDefinition = { "kind": "statement" } & ReportQuery | { "kind": "exploration" } & ExploreQuery | { "kind": "investment" } & InvestmentReportQuery | { "kind": "business" } & BusinessReportQuery;

export type SavedKind = "statement" | "exploration" | "investment" | "business";

export type SaveReport = { name: string, notes: string, definition: SavedDefinition, };

export type EditReport = { id: string, name?: string, notes?: string, 
/**
 * What it shows now. It must be of the kind it was saved as.
 */
definition?: SavedDefinition, };

export type SavedReportRef = { id: string, };

export type SavedReportEntry = { id: string, name: string, notes: string, kind: SavedKind, 
/**
 * For a statement or an investment report, which, such as `balance-sheet` or `portfolio`.
 */
report: string | null, };

export type SavedReportView = { id: string, name: string, notes: string, definition: SavedDefinition, };

export type ReconciliationReportQuery = { 
/**
 * The account, by id or by path. Leave out for the first account in the chart that has
 * been reconciled.
 */
account?: string, 
/**
 * Which of its reconciliations, by id. Leave out for the latest.
 */
reconciliation?: string, };

export type ReconciliationReportView = { 
/**
 * Every account that has been reconciled, in the chart's order.
 */
accounts: Array<AccountRef>, 
/**
 * The account shown; `null` where none has been reconciled.
 */
account: AccountRef | null, 
/**
 * Its reconciliations, latest first.
 */
reconciliations: Array<ReconciliationChoice>, 
/**
 * The reconciliation shown.
 */
report: ReconciliationReport | null, };

export type ReconciliationChoice = { id: string, statementDate: string, 
/**
 * The statement's closing balance, signed as the account reads.
 */
closing: string, 
/**
 * Whether it no longer adds up.
 */
changed: boolean, };

export type ReconciliationReport = { id: string, statementDate: string, 
/**
 * The reconciled balance before it, and the statement's closing balance.
 */
opening: string, closing: string, 
/**
 * What the lines it covered added to the balance, and took off it.
 */
added: string, takenOff: string, 
/**
 * The lines it covered, in the register's order.
 */
covered: Array<ReconciledLine>, 
/**
 * What was not yet on the statement on its date: lines dated then or before that neither it
 * nor a reconciliation before it covered.
 */
outstanding: Array<ReconciledLine>, 
/**
 * From the statement's balance to the book's: what was not yet on the statement, adding to
 * the balance and taking off it, and what the statement had that the book dates later,
 * each as it moves the balance.
 */
outstandingAdded: string, outstandingTakenOff: string, bookedLater: string, 
/**
 * The account's balance in the book at the end of the statement's date.
 */
bookBalance: string, 
/**
 * The statement's balance and what was outstanding, less the book's balance: nought when
 * they agree.
 */
difference: string, 
/**
 * A line it covered has since been changed, deleted or taken out of reconciled.
 */
changed: boolean, finishedAt: string, finishedBy: string, 
/**
 * The file of the statement it was done against.
 */
statementFile: string | null, 
/**
 * The bank's statement, kept as a document.
 */
document: DocumentSummary | null, };

export type ReconciledLine = { transactionId: string, date: string, number: string | null, description: string, memo: string, 
/**
 * As the account reads it.
 */
amount: string, 
/**
 * For a line not yet on the statement: the date of the later statement that covered it,
 * if one has.
 */
reconciledOn: string | null, };

export type DocumentKind = "receipt" | "invoice" | "credit_note" | "statement" | "contract" | "other";

export type DocumentState = "waiting" | "filed" | "superseded";

export type DocumentOrigin = "added" | "dropped" | "pasted" | "folder" | "statement";

export type DocumentFile = { fileName: string, 
/**
 * The file's bytes, as base64.
 */
content: string, };

export type AddDocuments = { files: Array<DocumentFile>, origin: DocumentOrigin, 
/**
 * What kind they are, where the person said.
 */
kind?: DocumentKind, 
/**
 * Something to link each of them to as it comes in. They are then filed at once.
 */
link?: DocumentTargetRef, };

export type DocumentTargetRef = { "type": "transaction" } & TargetId | { "type": "reconciliation" } & TargetId;

export type TargetId = { id: string, };

export type AddedDocuments = { 
/**
 * The documents added, in the order their files came.
 */
added: Array<string>, 
/**
 * Files whose content the book already has: they are not added again.
 */
duplicates: Array<DuplicateDocument>, 
/**
 * Files that could not be kept, each with why.
 */
refused: Array<RefusedFile>, };

export type DuplicateDocument = { fileName: string, 
/**
 * The document that already holds it.
 */
id: string, title: string, addedAt: string, 
/**
 * Whether that document's own file was missing or altered, and this one has taken its place.
 */
putBack: boolean, };

export type RefusedFile = { fileName: string, 
/**
 * Why: `document.unsupported`, `document.too_large`, `document.empty` or
 * `document.not_base64`.
 */
code: string, };

export type EditDocument = { id: string, kind: DocumentKind, title: string, 
/**
 * The date on it, as YYYY-MM-DD.
 */
issuedOn: string | null, dueOn: string | null, supplier: string, number: string | null, 
/**
 * The code of the currency its total and tax are in. The book's own when left out.
 */
currency: string | null, total: string | null, tax: string | null, notes: string, };

export type DocumentLink = { document: string, target: DocumentTargetRef, };

export type DocumentIds = { ids: Array<string>, };

export type DocumentsQuery = { 
/**
 * In the filter language: words, looked for in the record and in the text read; and
 * `amount>50`, `from:2026-01`, `to:`, `kind:receipt`, `supplier:grocer`,
 * `state:waiting` and `linked:no` terms.
 */
filter: string, 
/**
 * Only documents that stand here.
 */
state?: DocumentState, 
/**
 * Only documents of this kind.
 */
kind?: DocumentKind, offset: number, limit: number, 
/**
 * The reader's locale, such as en-US, for a date a document prints that could be read
 * either way.
 */
locale?: string, 
/**
 * Only documents waiting to be reviewed that stand here in review.
 */
review?: ReviewStatus, };

export type DocumentQuery = { id: string, };

export type DocumentsView = { 
/**
 * How many documents the book holds.
 */
totalCount: number, 
/**
 * How many of them the filter, state and kind keep.
 */
matchCount: number, offset: number, rows: Array<DocumentRowView>, 
/**
 * How many documents stand where, in the whole book.
 */
waiting: number, filed: number, superseded: number, 
/**
 * Filter terms that could not be understood and were left out.
 */
ignored: Array<string>, 
/**
 * Whether documents are being read here, and how many wait.
 */
reading: ReadingProgress, 
/**
 * How the documents waiting to be reviewed stand.
 */
review: ReviewCounts, };

export type DocumentRowView = { id: string, 
/**
 * The row's position among those kept, counting from 0.
 */
index: number, kind: DocumentKind, state: DocumentState, 
/**
 * The title, or the file's name where it has none.
 */
title: string, fileName: string, mediaType: string, 
/**
 * In bytes.
 */
size: number, issuedOn: string | null, supplier: string, total: string | null, 
/**
 * The code of the currency its total is in.
 */
currency: string | null, 
/**
 * How many things it is linked to.
 */
links: number, addedAt: string, reading: ReadingStatus, 
/**
 * Where it stands in review, while it waits to be reviewed.
 */
review: ReviewStatus | null, };

export type DocumentSummary = { id: string, 
/**
 * The title, or the file's name where it has none.
 */
title: string, kind: DocumentKind, state: DocumentState, mediaType: string, };

export type DocumentView = { id: string, kind: DocumentKind, state: DocumentState, 
/**
 * The title as the person gave it: empty where they gave none.
 */
title: string, fileName: string, mediaType: string, size: number, 
/**
 * The BLAKE3 hash its original is kept under.
 */
hash: string, issuedOn: string | null, dueOn: string | null, supplier: string, number: string | null, currency: CommodityView | null, total: string | null, tax: string | null, notes: string, origin: DocumentOrigin, addedAt: string, addedBy: string, supersededBy: DocumentSummary | null, 
/**
 * Older versions it replaced.
 */
supersedes: Array<DocumentSummary>, 
/**
 * What it is linked to: transactions, then a statement, then reconciliations.
 */
links: Array<DocumentLinkView>, 
/**
 * Whether its original is in the documents folder at the size recorded.
 */
originalPresent: boolean, 
/**
 * The first day it may be deleted, while a keeping period holds it.
 */
keptUntil: string | null, 
/**
 * The bill entered from it. The document then stays with the bill: it cannot be sent back
 * to review, replaced or deleted.
 */
bill: InvoiceLink | null, 
/**
 * What reading it found.
 */
reading: DocumentReadingView, };

export type DocumentLinkView = { "type": "transaction" } & LinkedTransaction | { "type": "statement" } & LinkedStatement | { "type": "reconciliation" } & LinkedReconciliation;

export type LinkedTransaction = { id: string, date: string, description: string, 
/**
 * What it moved: the sum of its debits, in its currency.
 */
amount: string, currency: CommodityView, 
/**
 * The accounts it touches, by path.
 */
accounts: Array<string>, };

export type LinkedStatement = { id: string, account: AccountRef, fileName: string, startsOn: string | null, endsOn: string | null, };

export type LinkedReconciliation = { id: string, account: AccountRef, statementDate: string, };

export type DocumentOriginalView = { fileName: string, mediaType: string, 
/**
 * The file's bytes, as base64.
 */
content: string, };

export type DocumentHistoryView = { entries: Array<DocumentHistoryEntry>, };

export type DocumentHistoryEntry = { changeSet: ChangeSetView, actor: string, changes: Array<DocumentChange>, };

export type DocumentChange = { "type": "added" } | { "type": "deleted" } | { "type": "field" } & FieldChange;

export type ReadingProgress = { on: boolean, waiting: number, 
/**
 * What stands in the way, in English, where none can be read because the reading helper
 * cannot be locked in. This is known a moment after it is first asked for.
 */
whyNot: string | null, };

export type ReadingStatus = "waiting" | "reading" | "read" | "failed" | "nothing_to_read" | "not_read";

export type DocumentReadingView = { status: ReadingStatus, 
/**
 * Why it could not be read, as a code; or `reader.not_locked`, where it has not been read
 * because nothing can be.
 */
code: string | null, 
/**
 * How many pages the document has. A long one has only its first pages read.
 */
pageCount: number, 
/**
 * The pages read, in order.
 */
pages: Array<ReadPageView>, 
/**
 * The text recognition engine that read any of its pages.
 */
engine: string | null, 
/**
 * All the text found, a line at a time, page after page.
 */
text: string, 
/**
 * An e-invoice's own data, from the XML file itself or the one a PDF carries.
 */
invoice: InvoiceView | null, readAt: string | null, 
/**
 * Whether it has a thumbnail to show.
 */
thumbnail: boolean, };

export type ReadPageView = { 
/**
 * Counting from 1.
 */
number: number, 
/**
 * The page's width and height in its own units: only the proportion matters.
 */
width: number, height: number, source: PageSource, 
/**
 * Whether a picture of the page was kept.
 */
picture: boolean, };

export type PageSource = "text" | "recognised" | "none";

export type DocumentPageQuery = { id: string, 
/**
 * Counting from 1.
 */
page: number, };

export type DocumentPageView = { number: number, 
/**
 * The picture as a `data:` address the screen can show, or none if none was kept.
 */
picture: string | null, 
/**
 * The picture's size, in pixels.
 */
width: number, height: number, lines: Array<PageLineView>, };

export type PageLineView = { text: string, x: number, y: number, width: number, height: number, };

export type DocumentThumbnailView = { 
/**
 * The thumbnail as a `data:` address, or none until the document has been read.
 */
picture: string | null, };

export type InvoiceView = { 
/**
 * CII or UBL.
 */
syntax: string, profile: string | null, creditNote: boolean, number: string | null, issuedOn: string | null, dueOn: string | null, currency: string | null, seller: InvoicePartyView, buyer: InvoicePartyView, net: string | null, tax: string | null, gross: string | null, due: string | null, taxes: Array<InvoiceTaxView>, iban: string | null, bic: string | null, reference: string | null, lines: Array<InvoiceLineView>, };

export type InvoicePartyView = { name: string | null, vatId: string | null, country: string | null, };

export type InvoiceTaxView = { category: string | null, rate: string | null, base: string | null, amount: string | null, };

export type InvoiceLineView = { name: string | null, quantity: string | null, unitPrice: string | null, net: string | null, };

export type ReviewCounts = { matches: number, check: number, ready: number, needsDetails: number, };

export type ReviewStatus = "matches" | "check" | "ready" | "needs_details" | "reading" | "unreadable";

export type DocumentReviewQuery = { id: string, 
/**
 * The reader's locale, as for the list of documents.
 */
locale?: string, };

export type DocumentReviewView = { id: string, status: ReviewStatus, 
/**
 * What kind of paper it is: as the person gave it, or else as it says it is.
 */
kind: DocumentKind, 
/**
 * Each field: as the person gave it, as an e-invoice gives it, or as reading found it.
 */
fields: Array<ReviewField>, 
/**
 * The currency of its amounts.
 */
currency: CommodityView, 
/**
 * The transactions it may be, the likeliest first.
 */
candidates: Array<ReviewCandidate>, 
/**
 * A transaction to enter for it, where none is it.
 */
draft: DraftView | null, 
/**
 * The lines its e-invoice gives a bill entered from it, each with the tax code of its
 * category and rate; empty where a bill would be one line of its total.
 */
billLines: Array<BillLineView>, 
/**
 * What is still to be given before it can be dealt with: field names, and `accounts`.
 */
missing: Array<string>, };

export type BillLineView = { description: string, quantity: string, 
/**
 * What is counted, in Grev's words, such as `hour`; empty for pieces of nothing in
 * particular.
 */
unit: string, price: string, amount: string, 
/**
 * The tax code it is under, by its code; none where it is taxed under none.
 */
taxCode: string | null, };

export type FieldName = "issuedOn" | "dueOn" | "supplier" | "number" | "total" | "tax";

export type FieldSource = "given" | "invoice" | "read" | "missing";

export type ReviewField = { name: FieldName, 
/**
 * Dates as YYYY-MM-DD and amounts as decimal text with a point.
 */
value: string | null, source: FieldSource, 
/**
 * How sure reading is of it, from 0 to 100.
 */
confidence: number, 
/**
 * Where on which page it was found: the page counting from 1, and the box in
 * ten-thousandths of the page from its top left corner.
 */
place: FieldPlace | null, };

export type FieldPlace = { page: number, x: number, y: number, width: number, height: number, };

export type ReviewCandidate = { transaction: LinkedTransaction, 
/**
 * From 0 to 100.
 */
score: number, 
/**
 * How many days after the document's date it was entered; before it, negative.
 */
days: number, 
/**
 * Whether its words share the supplier's.
 */
words: boolean, 
/**
 * Whether it gives the document's number.
 */
number: boolean, 
/**
 * Whether it already has a document of this kind.
 */
hasDocument: boolean, };

export type DraftView = { date: string, description: string, 
/**
 * The total, always positive.
 */
amount: string, 
/**
 * The account the money left, or for a refund came into.
 */
paidFrom: AccountRef | null, 
/**
 * The income or expense account on the other side.
 */
other: AccountRef | null, 
/**
 * Whether money comes in rather than going out: a credit note or a refund.
 */
incoming: boolean, 
/**
 * How sure the accounts are, from 0 to 99, and how many earlier transactions agree.
 */
confidence: number, examples: number, };

export type ConfirmedFields = { kind: DocumentKind, issuedOn: string | null, dueOn: string | null, supplier: string, number: string | null, 
/**
 * The ISO code of its currency, or the book's own where none is given.
 */
currency?: string, total: string | null, tax: string | null, };

export type ConfirmAction = { "type": "link", transaction: string, } | { "type": "enter" } & EnterDraft | { "type": "file" } | { "type": "bill" } & BillDraft;

export type EnterDraft = { date: string, description: string, 
/**
 * The total, positive.
 */
amount: string, paidFrom: string, other: string, 
/**
 * Whether money comes in rather than going out.
 */
incoming: boolean, };

export type ConfirmDocument = { id: string, fields: ConfirmedFields, action: ConfirmAction, };

export type ConfirmedDocument = { id: string, 
/**
 * The transaction it was linked to, entered or already there.
 */
transaction: string | null, };

export type LinkSureMatches = { 
/**
 * The reader's locale, as for the list of documents.
 */
locale?: string, };

export type SupersedeDocument = { 
/**
 * The document the file is a newer version of.
 */
id: string, file: DocumentFile, origin: DocumentOrigin, };

export type CountedFrom = "date" | "year_end";

export type SetRetention = { kind: DocumentKind, 
/**
 * From 1 to 100 years, or none for no set time.
 */
years: number | null, countedFrom: CountedFrom, };

export type RemoveOriginals = { 
/**
 * The originals, by hash.
 */
hashes: Array<string>, };

export type RemovedOriginals = { count: number, 
/**
 * The room given back.
 */
kilobytes: number, 
/**
 * Originals that could not be taken out of the folder, by hash. They are still listed.
 */
failed: Array<string>, };

export type KeepingView = { 
/**
 * Every kind of document, with its period.
 */
kinds: Array<KindKeepingView>, 
/**
 * Documents past their period, the longest past first. At most 500.
 */
past: Array<PastDocumentView>, 
/**
 * How many documents are past their period in all.
 */
pastCount: number, 
/**
 * The day the periods were reckoned on.
 */
today: string, };

export type DocumentSpaceView = { 
/**
 * Every original in the documents folder.
 */
originals: SpaceView, 
/**
 * Those no document in the book holds.
 */
loose: SpaceView, 
/**
 * What the cache of what reading found takes.
 */
cacheKilobytes: number, };

export type KindKeepingView = { kind: DocumentKind, 
/**
 * How many years they are kept, or none for no set time.
 */
years: number | null, countedFrom: CountedFrom, 
/**
 * How many documents of this kind their period still holds.
 */
kept: number, 
/**
 * How many are past it, and may go.
 */
past: number, };

export type PastDocumentView = { id: string, 
/**
 * The title, or the file's name where it has none.
 */
title: string, kind: DocumentKind, state: DocumentState, 
/**
 * The day its period counts from: the date on it, or the day it was added.
 */
dated: string, 
/**
 * The first day it could go.
 */
mayGoOn: string, };

export type SpaceView = { count: number, kilobytes: number, };

export type LooseOriginalsView = { 
/**
 * Those whose document left the book last come first.
 */
originals: Array<LooseOriginalView>, };

export type LooseOriginalView = { hash: string, 
/**
 * In bytes.
 */
size: number, 
/**
 * The name its file had, or empty where the history knows nothing of it.
 */
fileName: string, title: string, kind: DocumentKind | null, supplier: string, issuedOn: string | null, 
/**
 * When its document left the book: deleted, or its adding undone.
 */
leftAt: string | null, };

export type SecurityInput = { 
/**
 * The symbol it is known by, such as `NWT`.
 */
code: string, name: string, 
/**
 * Where it is listed, such as `NYSE`. Empty for nowhere in particular.
 */
exchange: string, 
/**
 * How many decimal places a holding of it has: 0 for whole shares, 3 or 4 for a fund's
 * units. It cannot change once anything is held in it.
 */
places: number, 
/**
 * An ISIN, a CUSIP or another code it is known by.
 */
identifier: string, 
/**
 * Its symbol at the price service, such as `NWT.US`. Empty to work it out.
 */
quoteSymbol: string, 
/**
 * The currency the price service quotes it in, as the service's search said, such as
 * `GBX` for pence. Leave out to keep what it was.
 */
quoteCurrency?: string, 
/**
 * Whether its prices are fetched, once fetching is turned on.
 */
fetch: boolean, };

export type AddressInput = { 
/**
 * The street lines, one to a line.
 */
lines: string, postcode: string, city: string, 
/**
 * A state, county or province, such as `WA`.
 */
region: string, 
/**
 * An ISO 3166 country code, such as `US` or `DE`.
 */
country: string, };

export type BusinessDetailsInput = { name: string, address: AddressInput, 
/**
 * The person to ask, as e-invoices name one.
 */
contact: string, email: string, phone: string, website: string, vatId: string, taxNumber: string, 
/**
 * A company registration, such as a commercial register's entry.
 */
registration: string, salesTaxPermit: string, 
/**
 * Whether the business charges no VAT under Germany's small-business exemption.
 */
smallBusiness: boolean, iban: string, bic: string, 
/**
 * How to pay, in words, for whoever does not pay by IBAN.
 */
paymentWords: string, 
/**
 * The picture set at the head of each invoice: a document's id, or empty for none.
 */
logo: string, 
/**
 * A picture to make the logo instead of `logo`, as the interface read it. It is kept with
 * the book as a filed document in the same step, unless the very same file is kept
 * already, which is then the logo.
 */
logoFile?: DocumentFile, 
/**
 * The language invoices are written in unless a contact says otherwise: `en` or `de`.
 */
language: string, 
/**
 * The terms contacts have unless they say otherwise: by id, or empty for none.
 */
terms: string, 
/**
 * The account what customers owe is kept in, in the book's currency: by id or path. A
 * path no account has yet is made, as an asset under the account above it. Empty leaves
 * the account that has the role as it is.
 */
receivable: string, 
/**
 * The account what is owed to suppliers is kept in, in the book's currency, as above but
 * a liability.
 */
payable: string, 
/**
 * Where discounts customers take for paying early are kept: an expense account, by id or
 * path, or empty for none.
 */
discountAllowed: string, 
/**
 * Where discounts the business takes from suppliers are kept: an income account, as above.
 */
discountReceived: string, 
/**
 * Where small differences written off are kept: an expense or income account, as above.
 */
writeOff: string, };

export type BusinessView = { 
/**
 * Whether the business's details have been given.
 */
setUp: boolean, 
/**
 * The details as given. `receivable` and `payable` are the accounts in the book's currency
 * that new documents go to, by path, or empty where there is none.
 */
details: BusinessDetailsInput, 
/**
 * The accounts that hold what customers owe: one for each currency, or more in a book from
 * GnuCash.
 */
receivable: Array<AccountRef>, 
/**
 * The accounts that hold what is owed to suppliers, likewise.
 */
payable: Array<AccountRef>, customers: number, suppliers: number, employees: number, taxCodes: number, 
/**
 * The languages invoices can be written in, by code.
 */
languages: Array<string>, };

export type ContactRole = "customer" | "supplier" | "employee";

export type DocumentFormat = "pdf" | "factur_x" | "xrechnung";

export type ContactInput = { name: string, customer: boolean, supplier: boolean, employee: boolean, 
/**
 * Their number as a customer. Empty gives them the next in the customers' series.
 */
customerNumber: string, supplierNumber: string, employeeNumber: string, 
/**
 * The person to ask.
 */
contact: string, email: string, phone: string, address: AddressInput, 
/**
 * Where goods go, where that differs.
 */
delivery: AddressInput, vatId: string, taxNumber: string, registration: string, 
/**
 * Where e-invoices reach them: a scheme, such as `EM` for an email address or `0204` for
 * a German public body's Leitweg-ID.
 */
endpointScheme: string, endpointId: string, 
/**
 * The reference they ask for on every invoice, such as a Leitweg-ID.
 */
buyerReference: string, iban: string, bic: string, 
/**
 * The currency their documents are in, by code. Empty for the book's.
 */
currency: string, 
/**
 * Their terms, by id. Empty for the business's.
 */
terms: string, 
/**
 * The tax code their lines take unless a line says otherwise, by id or code. Empty for
 * none.
 */
taxCode: string, 
/**
 * Why a customer is exempt from US sales tax: a reason's code, such as `resale`.
 */
exemptReason: string, exemptCertificate: string, 
/**
 * When the exemption certificate runs out, as `YYYY-MM-DD`, or empty.
 */
exemptUntil: string, 
/**
 * Where their lines are posted unless a line says otherwise: by id or path, or empty.
 */
incomeAccount: string, expenseAccount: string, 
/**
 * For an employee: the company card account their card payments are charged to.
 */
cardAccount: string, pricesIncludeTax: boolean, 
/**
 * A discount on every line, as a percentage such as `2.5`. Empty for none.
 */
discount: string, 
/**
 * The most they may owe, as an amount in their currency. Empty for no limit.
 */
creditLimit: string, 
/**
 * The language their documents are written in, `en` or `de`, or empty for the
 * business's.
 */
language: string, documentFormat: DocumentFormat, notes: string, active: boolean, };

export type EditContact = { id: string, 
/**
 * Every detail as it is to be.
 */
contact: ContactInput, };

export type ContactRef = { id: string, };

export type ContactsQuery = { 
/**
 * Only those with this role. Leave out for all.
 */
role?: ContactRole, 
/**
 * Words each listed contact's name, number, email or city holds.
 */
search: string, 
/**
 * Whether to list contacts no longer active too.
 */
inactive: boolean, };

export type ContactSummary = { id: string, name: string, customer: boolean, supplier: boolean, employee: boolean, customerNumber: string, supplierNumber: string, employeeNumber: string, email: string, phone: string, city: string, country: string, active: boolean, };

export type NextNumbers = { customer: string, supplier: string, employee: string, };

export type ContactsView = { contacts: Array<ContactSummary>, 
/**
 * How many contacts there are of each role, active or not, and how many are inactive.
 */
customers: number, suppliers: number, employees: number, inactive: number, next: NextNumbers, };

export type ContactView = { id: string, 
/**
 * The contact as stored: numbers given, references by id.
 */
contact: ContactInput, currency: CommodityView | null, terms: TermsRefView | null, taxCode: TaxCodeRefView | null, incomeAccount: AccountRef | null, expenseAccount: AccountRef | null, cardAccount: AccountRef | null, 
/**
 * Whether nothing names it, so it can be deleted rather than made inactive.
 */
deletable: boolean, };

export type TermsKindView = "days" | "next_month";

export type TermsInput = { name: string, kind: TermsKindView, 
/**
 * How many days after the date, or which day of the month.
 */
due: number, 
/**
 * For `next_month`: the last day of a month whose documents fall due the next month.
 * Nought or less counts back from the month's end.
 */
cutoff: number, 
/**
 * How long an early-payment discount holds: days, or the day of the month. Nought for
 * no discount.
 */
discountDays: number, 
/**
 * The early-payment discount, as a percentage such as `2`. Empty for none.
 */
discount: string, active: boolean, };

export type SaveTerms = { 
/**
 * The terms to change; leave out for new ones.
 */
id?: string, terms: TermsInput, };

export type TermsRef = { id: string, };

export type TermsRefView = { id: string, name: string, };

export type TermsView = { id: string, terms: TermsInput, 
/**
 * When a document dated `example_date` would fall due.
 */
exampleDate: string, exampleDue: string, 
/**
 * Until when paying it early would earn the discount, where there is one.
 */
exampleDiscount: string | null, 
/**
 * Whether the business or any contact has these terms.
 */
inUse: boolean, };

export type TermsListView = { terms: Array<TermsView>, 
/**
 * The business's own terms, by id, where it has some.
 */
defaultTerms: string | null, };

export type TaxRateValueInput = { 
/**
 * The value being kept or changed; leave out for a new one.
 */
id?: string, 
/**
 * The day it takes effect, as `YYYY-MM-DD`.
 */
from: string, 
/**
 * A percentage, such as `6.5`.
 */
rate: string, 
/**
 * Where it came from. Empty for typed.
 */
source: string, };

export type TaxRateInput = { 
/**
 * A short code, such as `WA` or `DE-S`.
 */
code: string, name: string, 
/**
 * Where tax charged on sales at this rate is kept: an account by id or path. A path no
 * account has yet is made, as a liability. Empty to choose later.
 */
salesAccount: string, 
/**
 * Where tax paid on purchases that is reclaimed is kept, made as an asset where new.
 */
purchasesAccount: string, active: boolean, 
/**
 * Its values, each from a date. At least one.
 */
values: Array<TaxRateValueInput>, };

export type SaveTaxRate = { 
/**
 * The rate to change; leave out for a new one.
 */
id?: string, rate: TaxRateInput, };

export type TaxRef = { id: string, };

export type TaxCodeInput = { 
/**
 * A short code, such as `SEA` or `DE19`.
 */
code: string, name: string, 
/**
 * Whether it is offered on sales, and on purchases.
 */
sales: boolean, purchases: boolean, 
/**
 * Whether tax paid on purchases is reclaimed, as VAT is, rather than part of their cost,
 * as US sales tax is.
 */
recoverable: boolean, 
/**
 * Whether the buyer works the tax out and owes it: reverse charge, use tax.
 */
selfAssessed: boolean, 
/**
 * Its category in an e-invoice: `S`, `Z`, `E`, `AE`, `K`, `G` or `O`. Empty where it
 * is not VAT.
 */
category: string, 
/**
 * Why no tax is charged, where none is: a VATEX code, and in words.
 */
exemptionCode: string, exemptionReason: string, 
/**
 * Whether a discount taken for paying early lowers the tax, as it does under VAT.
 */
discountLowers: boolean, 
/**
 * What an invoice taxed under it must say, by language code.
 */
notes: { [key in string]: string }, active: boolean, 
/**
 * The rates it adds up, in order, each by id or code. None charges no tax.
 */
rates: Array<string>, };

export type SaveTaxCode = { 
/**
 * The code to change; leave out for a new one.
 */
id?: string, code: TaxCodeInput, };

export type TaxCodeRefView = { id: string, code: string, name: string, };

export type TaxRateRefView = { id: string, code: string, name: string, };

export type TaxCodeView = { id: string, 
/**
 * The code as stored, its rates by id.
 */
code: TaxCodeInput, rates: Array<TaxRateRefView>, 
/**
 * The pack it came from, such as `us`, or empty for one typed.
 */
pack: string, 
/**
 * What it charges on the day, as a percentage: its rates added up. `None` where one of
 * them has no value yet on that day.
 */
rate: string | null, 
/**
 * Whether it has a fixed rate, so that nothing new can be taxed under it.
 */
fixed: boolean, 
/**
 * Whether a contact or an account names it.
 */
inUse: boolean, };

export type TaxRateView = { id: string, 
/**
 * The rate as stored, its values oldest first, its accounts by id.
 */
rate: TaxRateInput, pack: string, salesAccount: AccountRef | null, purchasesAccount: AccountRef | null, 
/**
 * What it is on the day, as a percentage; `None` before its first value.
 */
today: string | null, 
/**
 * Whether it is a fixed amount, or a percentage taken off, from one of GnuCash's tax
 * tables: kept for the documents that charged it, and never charged again.
 */
fixed: boolean, 
/**
 * The codes that add it up, by code.
 */
usedBy: Array<string>, };

export type TaxCodesQuery = { 
/**
 * The day rates are given for. Leave out for today.
 */
on?: string, };

export type TaxCodesView = { 
/**
 * The day rates are given for.
 */
on: string, codes: Array<TaxCodeView>, rates: Array<TaxRateView>, };

export type InstallTaxPack = { 
/**
 * The pack, such as `us` or `de`.
 */
pack: string, 
/**
 * What to install from it: for `us`, states by code, such as `WA`; for `de`, its codes.
 * Leave empty for everything it holds.
 */
choices: Array<string>, 
/**
 * Where tax charged on sales is kept: an account by id or path, made as a liability where
 * new.
 */
salesAccount: string, 
/**
 * Where tax paid on purchases that is reclaimed is kept, made as an asset where new. Only
 * a pack whose tax is reclaimed needs one.
 */
purchasesAccount: string, 
/**
 * Whether each rate keeps its tax in an account of its own, under the one given.
 */
accountPerRate: boolean, };

export type TaxPackInstalled = { codes: number, rates: number, };

export type TaxPackChoice = { 
/**
 * A state's code, such as `WA`, or a code such as `DE19`.
 */
code: string, name: string, 
/**
 * Its rate today, as a percentage, where it has one.
 */
rate: string | null, 
/**
 * Whether the book already has it.
 */
installed: boolean, 
/**
 * Where there is no such tax, as in a state without sales tax.
 */
none: boolean, };

export type TaxPackView = { id: string, name: string, 
/**
 * When its rates were last checked against their sources, as `YYYY-MM-DD`.
 */
checked: string, 
/**
 * Whether tax paid on purchases is reclaimed, so the pack needs an account for it.
 */
reclaimed: boolean, choices: Array<TaxPackChoice>, 
/**
 * Reasons a customer can be exempt, by code, where the pack has them.
 */
exemptions: Array<TaxExemptionView>, };

export type TaxExemptionView = { code: string, name: string, };

export type TaxPacksView = { packs: Array<TaxPackView>, };

export type RateWritten = "percent" | "fraction";

export type TaxRateLayoutView = { 
/**
 * A text encoding's label, such as `windows-1252`, or empty to work it out.
 */
encoding: string, 
/**
 * What separates the columns: `,`, `;`, a tab or `|`.
 */
delimiter: string, 
/**
 * Lines before the first row.
 */
skip: number, 
/**
 * Whether the first row names the columns.
 */
header: boolean, 
/**
 * Where each rate's code is.
 */
code: number | null, 
/**
 * Where its name is, where the file gives one.
 */
name: number | null, rate: number | null, written: RateWritten, decimal: DecimalMark, 
/**
 * Where the date each rate takes effect is, where the file gives one.
 */
from: number | null, dateOrder: DateOrder, };

export type TaxRateFileInput = { fileName: string, 
/**
 * The file's bytes, in base64.
 */
content: string, 
/**
 * How to read it. Leave out to have a layout proposed.
 */
layout?: TaxRateLayoutView, 
/**
 * The day the rates take effect, for a file that does not say: `YYYY-MM-DD`.
 */
from?: string, 
/**
 * The order the person writes dates in, for a file that leaves it open.
 */
usualDateOrder?: DateOrder, 
/**
 * Only these codes from the file, where some are chosen. Leave empty for every line.
 */
only: Array<string>, 
/**
 * Where the tax of new rates is kept: an account by id or path. Empty to choose later.
 */
salesAccount: string, };

export type TaxRateChange = "new" | "value" | "same";

export type TaxRatePreviewLine = { 
/**
 * The line of the file it is on, counting from 1.
 */
line: number, code: string, name: string, 
/**
 * The rate as a percentage.
 */
rate: string, from: string, change: TaxRateChange, };

export type TaxRatePreview = { 
/**
 * The layout given, or the one proposed.
 */
layout: TaxRateLayoutView, 
/**
 * Whether the layout says where the codes and rates are, and when they take effect.
 */
complete: boolean, 
/**
 * The column names from the header row, or nothing when the file has none.
 */
header: Array<string>, 
/**
 * The first rows, as written.
 */
rows: Array<Array<string>>, 
/**
 * How many columns the widest row has.
 */
columns: number, 
/**
 * The first of the lines it would bring in.
 */
lines: Array<TaxRatePreviewLine>, 
/**
 * How many lines it would bring in.
 */
count: number, 
/**
 * Lines that would not come in, and why.
 */
problems: Array<PriceFileProblem>, };

export type SeriesKind = "invoice" | "credit_note" | "quote" | "voucher" | "bill" | "customer" | "supplier" | "employee" | "job";

export type SeriesInput = { kind: SeriesKind, name: string, 
/**
 * How a number is written, such as `INV-{year}-{number:4}`: `{number}` or `{number:4}`
 * for the number, padded with noughts to so many digits, and `{year}` or `{yy}` for the
 * year.
 */
pattern: string, 
/**
 * Whether numbering starts again each year.
 */
yearly: boolean, 
/**
 * The number to start from.
 */
first: number, 
/**
 * Whether new numbers of its kind come from it. One series of each kind is.
 */
active: boolean, };

export type SaveSeries = { 
/**
 * The series to change; leave out for a new one.
 */
id?: string, series: SeriesInput, };

export type SeriesView = { id: string, series: SeriesInput, 
/**
 * The next number it would give, as written; empty for one that gives no more.
 */
next: string, };

export type SeriesListView = { series: Array<SeriesView>, };

export type InvoiceKind = "invoice" | "credit_note" | "quote" | "template" | "bill" | "supplier_credit" | "voucher";

export type InvoiceState = "draft" | "issued" | "cancelled" | "accepted" | "declined";

export type InvoiceSide = "sales" | "purchases";

export type InvoiceLineInput = { 
/**
 * In a change, the line this one is. Leave out for a new line.
 */
id?: string, description: string, 
/**
 * How many, as decimal text such as `10` or `0.25`; empty for one.
 */
quantity: string, 
/**
 * The price of one in the document's currency, as decimal text such as `85.50`.
 */
price: string, 
/**
 * What is counted, such as hour or day; empty for nothing in particular.
 */
unit: string, 
/**
 * A percentage off before tax, such as `10`; empty for none.
 */
discount: string, 
/**
 * The income or expense account, by id or path; empty for the contact's own, or the one
 * the business's documents usually post to.
 */
account: string, 
/**
 * The tax code, by id or code; empty for none.
 */
taxCode: string, 
/**
 * The period of service, as `YYYY-MM-DD`, where the line is for one.
 */
periodFrom?: string, periodTo?: string, 
/**
 * A voucher's line paid with the employee's company card.
 */
card: boolean, 
/**
 * The job it is for, by id or number; empty for none, or the document's own.
 */
job: string, 
/**
 * For a bill's or voucher's line: the customer to charge it on to, by id, number or name;
 * empty for none.
 */
chargeTo: string, 
/**
 * For an invoice's line: the line of a bill or voucher whose cost it charges on, by id.
 */
charges?: string, };

export type CostToCharge = { 
/**
 * The bill's or voucher's line, by id.
 */
line: string, 
/**
 * A percentage added to the cost, such as `15`; empty to charge it at cost.
 */
markup: string, };

export type SaveInvoice = { 
/**
 * The draft to change; leave out for a new one.
 */
id?: string, kind: InvoiceKind, 
/**
 * Who it is with: a contact's id, one of its numbers, or its name.
 */
contact: string, 
/**
 * The document's date, as `YYYY-MM-DD`; leave out for today.
 */
date?: string, 
/**
 * The date of supply, the tax point, where it is not the document's date. On a credit it
 * is the day its tax counts on; its rates are always those of what it credits.
 */
supplyDate?: string, 
/**
 * When payment is due, where it is not what the terms say. For a quote, the date it is
 * good until; left out, it does not expire.
 */
dueDate?: string, 
/**
 * The currency's code. Left out, a credit is in the currency of what it credits, and a
 * draft saved again for the same contact keeps its own; anything else is in the contact's,
 * or the book's.
 */
currency?: string, 
/**
 * Whether prices include tax. Left out, a draft saved again for the same contact stays as
 * it is, and a new credit is as what it credits; anything else is as the contact says.
 */
pricesIncludeTax?: boolean, 
/**
 * Terms of payment by id or name; leave out for the contact's, or the business's.
 */
terms?: string, 
/**
 * A bill's number as the supplier wrote it.
 */
theirNumber: string, 
/**
 * The buyer's order.
 */
orderRef: string, 
/**
 * The reference the buyer asks for; leave empty for the contact's.
 */
buyerRef: string, 
/**
 * Words printed on the document.
 */
notes: string, 
/**
 * Words kept beside it, never printed.
 */
memo: string, 
/**
 * For a credit note, the invoice it credits; for a supplier credit, the bill. By id or
 * number. A new one given no lines takes that document's lines. Left out when a draft is
 * saved again, it keeps what it credited; empty, it lets go of it.
 */
credits?: string, 
/**
 * The job it is for, by id or number; empty for none. It must be the contact's.
 */
job: string, lines: Array<InvoiceLineInput>, 
/**
 * For an invoice: costs waiting to be charged on to its customer, each added after the
 * lines as a line of its own.
 */
costs: Array<CostToCharge>, };

export type InvoiceRef = { id: string, };

export type IssueInvoice = { id: string, 
/**
 * For a document in another currency than an account it posts to: so much of the
 * account's currency for one of the document's, as decimal text. Leave out for the price
 * list's rate on its date.
 */
rate?: string, };

export type CancelInvoice = { id: string, 
/**
 * The credit note's date, as `YYYY-MM-DD`, which its tax counts on; leave out for today.
 */
date?: string, };

export type MarkSent = { id: string, 
/**
 * How it went, in the person's own words, such as by post.
 */
note: string, };

export type IssuedInvoice = { id: string, number: string, transaction: string, };

export type InvoicesQuery = { side: InvoiceSide, 
/**
 * One kind only; leave out for every kind on the side.
 */
kind?: InvoiceKind, 
/**
 * One state only; leave out for every state.
 */
state?: InvoiceState, 
/**
 * Only what is past due with something still to pay: never a credit, which is not owed,
 * nor a quote, which expires rather than falls due.
 */
overdue: boolean, 
/**
 * Only what is owed and falls due within seven days, or is overdue: the bills the Overview
 * counts as due, where bills are asked for. Never a bill that comes to less than nothing,
 * which the supplier owes instead.
 */
due: boolean, 
/**
 * Only those with one contact: an id, one of its numbers, or its name.
 */
contact?: string, 
/**
 * Only those for one job, by id or number: named on the document or on any of its lines.
 */
job?: string, 
/**
 * Words to find in the number, the contact's name or the notes.
 */
search: string, 
/**
 * The first document to send, counting from 0 among those listed.
 */
offset: number, 
/**
 * How many to send from there; leave out for every one.
 */
limit?: number, };

export type InvoiceSummary = { id: string, kind: InvoiceKind, state: InvoiceState, 
/**
 * Its number; empty for a draft, which has none yet.
 */
number: string, theirNumber: string, date: string, 
/**
 * When payment is due, once issued; never for a credit, which is not owed. For a quote,
 * the date it is good until, where it has one.
 */
dueDate: string | null, contact: string, contactName: string, currency: CommodityView, 
/**
 * What it comes to, as decimal text.
 */
total: string, 
/**
 * What is still to be paid or credited on it, as decimal text: below nought where it is
 * owed the other way round, as on a document that came to less than nothing.
 */
open: string, 
/**
 * Due before today, and something still open. For a quote: sent, and past the date it
 * is good until, so expired.
 */
overdue: boolean, 
/**
 * Whether it has gone out.
 */
sent: boolean, };

export type InvoiceTiles = { 
/**
 * Still open on everything issued or entered: owed to the business, or owed by it.
 */
open: string, 
/**
 * How many more documents have something open in other currencies.
 */
openOtherCurrencies: number, 
/**
 * Of that, what is past due, and on how many documents.
 */
overdue: string, overdueCount: number, 
/**
 * How many more are past due in other currencies, which no amount here covers.
 */
overdueOtherCurrencies: number, 
/**
 * What was issued or entered this month.
 */
thisMonth: string, 
/**
 * How many more were issued or entered this month in other currencies.
 */
thisMonthOtherCurrencies: number, 
/**
 * Drafts waiting, quotes among them, in any currency.
 */
drafts: number, 
/**
 * For purchases: what falls due within seven days.
 */
dueSoon: string, 
/**
 * How many more fall due within seven days in other currencies.
 */
dueSoonOtherCurrencies: number, 
/**
 * For purchases: what is owed to employees for their vouchers.
 */
toReimburse: string, 
/**
 * How many more vouchers are owed for in other currencies.
 */
toReimburseOtherCurrencies: number, 
/**
 * For quotes: what is issued and still good, waiting for the customer's answer, and on how
 * many quotes.
 */
waiting: string, waitingCount: number, 
/**
 * How many more wait for an answer in other currencies.
 */
waitingOtherCurrencies: number, 
/**
 * For quotes: what has been accepted and not yet made into an invoice, and on how many.
 */
toInvoice: string, toInvoiceCount: number, 
/**
 * How many more are accepted and not yet invoiced in other currencies.
 */
toInvoiceOtherCurrencies: number, 
/**
 * For quotes: how many passed the day they hold until with no answer, in any currency.
 */
expiredCount: number, };

export type InvoicesView = { side: InvoiceSide, 
/**
 * The book's own currency.
 */
currency: CommodityView, 
/**
 * Of every document on the side, not only of those listed. Where quotes alone are listed,
 * of every quote.
 */
tiles: InvoiceTiles, 
/**
 * How many documents the list holds: those the kind, the state and the words keep.
 */
matchCount: number, 
/**
 * The position of the first document sent, among those listed.
 */
offset: number, 
/**
 * The documents from there, newest first, as many as were asked for.
 */
invoices: Array<InvoiceSummary>, };

export type InvoicePageLine = { id: string, description: string, quantity: string, price: string, unit: string, 
/**
 * The percentage off, as decimal text; empty for none.
 */
discount: string, account: AccountRef | null, taxCode: InvoiceTaxCodeView | null, periodFrom: string | null, periodTo: string | null, 
/**
 * Its amount as typed: with tax where the document's prices include it.
 */
amount: string, 
/**
 * Its amount without tax.
 */
net: string, card: boolean, 
/**
 * The job it names itself.
 */
job: JobLink | null, 
/**
 * For a bill's or voucher's line: the customer it is charged on to.
 */
chargeTo: ContactLink | null, 
/**
 * For such a line: the invoice that charges it on, once one does.
 */
chargedBy: InvoiceLink | null, 
/**
 * For an invoice's line: the cost it charges on.
 */
charges: CostLink | null, };

export type ContactLink = { id: string, name: string, };

export type CostLink = { 
/**
 * The line, by id.
 */
line: string, bill: InvoiceLink, supplierName: string, 
/**
 * What it cost, before tax.
 */
net: string, };

export type InvoiceTaxCodeView = { id: string, code: string, name: string, };

export type InvoicePageTax = { code: string, codeName: string, rateCode: string, rateName: string, 
/**
 * The rate, as a percentage in decimal text. Empty for a fixed amount, which has none.
 */
rate: string, base: string, amount: string, };

export type CountryVat = { "type": "stated" } & StatedVat | { "type": "leftOut" } & VatLeftOut;

export type StatedVat = { currency: CommodityView, 
/**
 * All the document's VAT, as decimal text, with the sign its other figures have.
 */
amount: string, 
/**
 * The rate it was posted at. A document from GnuCash says none.
 */
rate: StatedRate | null, };

export type StatedRate = { 
/**
 * The code of the currency one of which it is for.
 */
from: string, 
/**
 * The code of the currency it is in.
 */
to: string, 
/**
 * As decimal text.
 */
rate: string, };

export type VatLeftOut = { 
/**
 * The code of that currency; empty where Grev cannot tell the country.
 */
currency: string, 
/**
 * The code of the currency the book keeps the VAT in.
 */
keptIn: string, why: VatLeftOutWhy, };

export type VatLeftOutWhy = "kept_in_another" | "posted_together" | "country_unknown";

export type InvoiceLink = { id: string, kind: InvoiceKind, state: InvoiceState, number: string, date: string, total: string, };

export type InvoiceSentView = { at: string, 
/**
 * marked or saved.
 */
how: string, format: string, note: string, 
/**
 * The copy kept of the file that went out, a filed document.
 */
copy: DocumentSummary | null, };

export type InvoicePage = { id: string, kind: InvoiceKind, state: InvoiceState, 
/**
 * Its number; empty for a draft not yet given one.
 */
number: string, theirNumber: string, contact: ContactSummary, date: string, supplyDate: string | null, 
/**
 * When payment is due: as kept once issued, or as the terms would make it today. A credit
 * has none, since it is not owed.
 */
dueDate: string | null, 
/**
 * The due date typed on the document itself, or `None` where its terms say when. A draft's
 * editor shows this, so that saving it never fixes the date its terms worked out.
 */
dueTyped: string | null, currency: CommodityView, pricesIncludeTax: boolean, 
/**
 * The terms, by id, and their name.
 */
terms: string | null, termsName: string, orderRef: string, buyerRef: string, notes: string, memo: string, lines: Array<InvoicePageLine>, 
/**
 * For a draft, the tax as it would be worked out now; once issued, as it was then.
 */
taxes: Array<InvoicePageTax>, 
/**
 * Its VAT in the currency of the country it is due in, where the document is in another and
 * must give it: as it was posted, or for a draft as it would be now. Of a template only what
 * leaves it out, since each invoice made from it takes a rate of its own. Nothing where a
 * draft cannot be issued yet.
 */
countryVat: CountryVat | null, net: string, tax: string, rounding: string, total: string, 
/**
 * What is still open on it, once issued: below nought where it is owed the other way
 * round, as on a document that came to less than nothing.
 */
open: string, 
/**
 * The invoice or bill this credits.
 */
credits: InvoiceLink | null, 
/**
 * The credit notes or supplier credits of this one.
 */
creditedBy: Array<InvoiceLink>, 
/**
 * What has been set against it once issued: payments, credits and anything else, each
 * by its allocation.
 */
settledBy: Array<SettledView>, 
/**
 * The transaction it posted, once issued.
 */
transaction: string | null, 
/**
 * The receivable or payable account it posted to.
 */
account: AccountRef | null, 
/**
 * The document a bill was entered from.
 */
document: DocumentSummary | null, sends: Array<InvoiceSentView>, 
/**
 * What the contact takes their documents as: the format to offer first.
 */
documentFormat: DocumentFormat, createdAt: string, issuedAt: string | null, 
/**
 * For a draft: the account for what is owed that issuing it would make, where the book has
 * none in its currency yet; for a template, that the first of its invoices would. It has no
 * id, and is named by its path.
 */
makes: AccountRef | null, 
/**
 * For a draft: whatever would stop it being issued now, such as a line with no price or
 * a rate with no value on its tax point. Empty when it can be.
 */
problems: Array<ErrorReport>, 
/**
 * The job it is for.
 */
job: JobLink | null, 
/**
 * For an invoice: the quote it was made from.
 */
quote: InvoiceLink | null, 
/**
 * For a quote: the invoices made from it.
 */
invoicedBy: Array<InvoiceLink>, 
/**
 * For a quote: sent, and past the date it is good until.
 */
expired: boolean, 
/**
 * For a template: the schedule that makes invoices from it.
 */
schedule: ScheduleView | null, 
/**
 * For a template: whether the invoices it makes are issued at once, rather than left as
 * drafts.
 */
repeatIssues: boolean, 
/**
 * For a draft invoice: how many costs wait to be charged on to its customer, in its
 * currency.
 */
costsWaiting: number, 
/**
 * And how many more wait in other currencies: a cost can go only on an invoice in its own.
 */
costsElsewhere: number, };

export type PostingLine = { account: AccountRef, 
/**
 * In the document's currency, as decimal text; positive is a debit.
 */
value: string, 
/**
 * In the account's own currency, where that differs.
 */
quantity: string | null, memo: string, };

export type IssuePreview = { id: string, kind: InvoiceKind, 
/**
 * The number it would take.
 */
number: string, date: string, 
/**
 * When payment will be due; none for a credit.
 */
dueDate: string | null, total: string, currency: CommodityView, 
/**
 * The account it would make for what is owed in its currency, where the book has none yet.
 */
makes: AccountRef | null, 
/**
 * The transaction it would post.
 */
posting: Array<PostingLine>, 
/**
 * The latest document of its series and year, where that one is dated after this one:
 * numbers then run out of date order, which is said, not refused.
 */
datedBefore: InvoiceLink | null, 
/**
 * The rate it would be posted at, for a document in another currency than an account it
 * posts to, as decimal text.
 */
rate: string | null, 
/**
 * Its VAT at that rate in the currency of the country it is due in, where the document is in
 * another and must give it.
 */
countryVat: CountryVat | null, 
/**
 * What stops it being issued, if anything.
 */
problem: ErrorReport | null, };

export type HeldBy = { 
/**
 * The document, by id.
 */
invoice: string, kind: InvoiceKind, number: string, };

export type PaymentKind = "received" | "paid" | "refund_to_them" | "refund_from_them";

export type OpenItemKind = "invoice" | "credit_note" | "bill" | "supplier_credit" | "voucher" | "payment" | "refund" | "other";

export type OpenItemView = { transaction: string, account: AccountRef, 
/**
 * Who it is with, by id; `None` where no contact was given.
 */
contact: string | null, contactName: string, kind: OpenItemKind, 
/**
 * The document holding it, by id, where one does.
 */
invoice: string | null, 
/**
 * The document's number, or the transaction's own.
 */
number: string, description: string, date: string, 
/**
 * When it falls due, for something owed.
 */
dueDate: string | null, 
/**
 * The account's currency.
 */
currency: CommodityView, 
/**
 * What it put in the account, the way the account is owed, as decimal text: positive for
 * what is owed, negative for a credit.
 */
amount: string, 
/**
 * What is still open on it, the same way.
 */
open: string, 
/**
 * Past due with something still owed.
 */
overdue: boolean, 
/**
 * How many days past due it is, where it is.
 */
daysOverdue: number, 
/**
 * The money account a payment or refund moved money through.
 */
money: AccountRef | null, };

export type OpenItemsQuery = { 
/**
 * One contact's, by id; leave out for everyone's.
 */
contact?: string, 
/**
 * One side: sales for receivable accounts, purchases for payable ones.
 */
side?: InvoiceSide, 
/**
 * As they stood at the end of this day; leave out for now.
 */
on?: string, 
/**
 * Settled items too.
 */
settled: boolean, };

export type OpenItemsView = { on: string, items: Array<OpenItemView>, };

export type PaymentShare = { 
/**
 * The item, by its transaction.
 */
item: string, 
/**
 * How much of it is settled, in its account's currency, as decimal text.
 */
amount: string, 
/**
 * Of that, the early-payment discount taken, as decimal text; empty for none.
 */
discount: string, };

export type RecordPayment = { 
/**
 * The contact, by id, number or name.
 */
contact: string, kind: PaymentKind, date: string, 
/**
 * The money account: a bank, cash or card account, by id or path.
 */
account: string, 
/**
 * What moved through it, as positive decimal text in its currency.
 */
amount: string, 
/**
 * The receivable or payable account; leave out for the one the payment being changed, or the
 * first item it settles, is in, or else the one in the contact's currency.
 */
owedAccount?: string, 
/**
 * What it settles. What is not shared out stays on account: as a credit, or of a refund as
 * money owed.
 */
shares: Array<PaymentShare>, 
/**
 * A small difference written off, as decimal text in the owed account's currency: what is
 * settled beyond the money that moved and the discounts taken. Where a payment being
 * changed was recorded with the same, it stays in the accounts it was put in.
 */
writeOff: string, 
/**
 * Where the money account's currency is not the owed account's: what one unit of the
 * money account's currency is worth in the owed account's, as decimal text; empty for the
 * rate the price list gives on the day. Leave out for the rate a payment being changed was
 * recorded at, where that is its own, or else for the price list's.
 */
rate?: string, 
/**
 * A cheque number or other reference.
 */
number: string, 
/**
 * What the transaction is called; empty for the contact's name.
 */
description: string, 
/**
 * The statement line waiting in the inbox that this payment is, by id.
 */
line?: string, };

export type EditPayment = { 
/**
 * The payment's transaction.
 */
transaction: string, payment: RecordPayment, };

export type Allocate = { 
/**
 * The item set against the others, by its transaction.
 */
from: string, 
/**
 * The account, where the item is in more than one; leave out otherwise.
 */
account?: string, 
/**
 * The items, and how much of each. Discounts are not taken here.
 */
to: Array<PaymentShare>, };

export type Unallocate = { 
/**
 * The allocations to take apart, by id.
 */
ids: Array<string>, };

export type PaymentDraftQuery = { contact: string, 
/**
 * What it is: for an edit, what the payment was recorded as, or what it is to be instead.
 */
kind: PaymentKind, date?: string, 
/**
 * The money that moved, as decimal text; leave out to settle everything open.
 */
amount?: string, account?: string, 
/**
 * The receivable or payable account whose items it is to settle, by id or path. Leave out
 * for the one the payment being changed, or the first item asked for, is in; or else the
 * one in the contact's currency or, while nothing is open there, another where something is.
 */
owedAccount?: string, 
/**
 * For an edit: the payment's transaction, whose own shares are open to it again.
 */
transaction?: string, 
/**
 * A statement line it is to be, whose date, amount and account it takes.
 */
line?: string, 
/**
 * Items to settle first, by transaction, such as the invoice the drawer was opened from.
 * Leave empty for what a payment being changed settled.
 */
items: Array<string>, 
/**
 * For money in another currency than the owed account's: what one unit of it is worth
 * there, as decimal text; empty for the rate the price list gives on the day. Leave out
 * for the rate a payment being changed was recorded at, where that is its own, or else for
 * the price list's.
 */
rate?: string, 
/**
 * A small difference to write off, as decimal text in the owed account's currency, which
 * settles as the money does; empty for none. Leave out for what a payment being changed
 * was recorded with, while the same money moves, or else for none.
 */
writeOff?: string, };

export type PaymentDraftItem = { item: OpenItemView, 
/**
 * What can be settled on it, as positive decimal text.
 */
settleable: string, 
/**
 * The share proposed, as decimal text; empty for none.
 */
share: string, 
/**
 * The early-payment discount paying it on the date earns, as decimal text; empty for none.
 */
discount: string, 
/**
 * The last day that discount holds.
 */
discountUntil: string | null, 
/**
 * Whether the share proposed takes that discount: the money then settles the rest of the
 * item.
 */
takeDiscount: boolean, };

export type PaymentOwed = { account: AccountRef, 
/**
 * How many of the contact's items are open there that the payment could settle.
 */
items: number, };

export type PaymentDraftView = { contact: ContactSummary, kind: PaymentKind, date: string, 
/**
 * The money account proposed: the line's, the edited payment's, or the last one used.
 */
account: AccountRef | null, 
/**
 * The money accounts to choose from.
 */
accounts: Array<AccountRef>, 
/**
 * The money that moved, as decimal text: the amount asked for, or what would settle
 * everything asked for. Empty where that takes a rate and there is none, and where the
 * amount asked for cannot be taken.
 */
amount: string, 
/**
 * What that money is worth in the owed account's currency, as decimal text, where there is
 * a rate to say.
 */
worth: string | null, 
/**
 * The receivable or payable account it would go through.
 */
owedAccount: AccountRef | null, 
/**
 * That account, where the book has none in the contact's currency yet and the payment would
 * make it.
 */
makes: AccountRef | null, 
/**
 * That account's currency.
 */
currency: CommodityView | null, 
/**
 * The accounts it could go through, that one among them: the one in the contact's currency
 * first, then any other where something is open that it could settle. One payment settles
 * items in one of them.
 */
owedAccounts: Array<PaymentOwed>, items: Array<PaymentDraftItem>, 
/**
 * What the shares leave over, which stays on account, as decimal text. Empty where there
 * is no rate to say what the money is worth.
 */
onAccount: string, number: string, description: string, 
/**
 * What is written off, as decimal text; empty for nothing.
 */
writeOff: string, 
/**
 * For money in another currency than the owed account's: what one unit of it is worth
 * there, as decimal text, to ten places. It is the rate asked for, the one a payment being
 * changed was recorded at, or the price list's on the date, where it has one.
 */
rate: string | null, 
/**
 * Where the business keeps discounts, where it has said.
 */
discountAccount: AccountRef | null, 
/**
 * Where a difference typed would be written off: the account a payment being changed wrote
 * one off to, or else where the business keeps them, where it has said.
 */
writeOffAccount: AccountRef | null, 
/**
 * What stops a payment being recorded, such as a business that has not said where what it
 * is owed is kept, or an amount too large to keep.
 */
problem: ErrorReport | null, };

export type AgeBasis = "due" | "issued";

export type AgeingQuery = { side: InvoiceSide, 
/**
 * At the end of this day; leave out for today.
 */
on?: string, basis: AgeBasis, 
/**
 * The order of the contacts.
 */
sort: BusinessSort, };

export type AgeingRow = { 
/**
 * The contact, by id; `None` for the totals, and for items with no contact.
 */
contact: string | null, contactName: string, 
/**
 * Five figures, as decimal text: not yet due (or issued today), 1 to 30 days, 31 to 60,
 * 61 to 90, and over 90.
 */
buckets: Array<string>, 
/**
 * Credits waiting to be set against something, as decimal text, never more than nought.
 */
credit: string, total: string, 
/**
 * The day the longest waiting of what is owed is counted from, by the basis: when it fell
 * due, or was issued. `None` where nothing is owed.
 */
oldest: string | null, };

export type AgeingGroup = { currency: CommodityView, rows: Array<AgeingRow>, total: AgeingRow, };

export type AgeingView = { side: InvoiceSide, on: string, basis: AgeBasis, sort: BusinessSort, 
/**
 * The book's own currency first.
 */
groups: Array<AgeingGroup>, };

export type ContactTiles = { 
/**
 * What they owe the business.
 */
owesYou: string, 
/**
 * How many more of their items are open in other currencies.
 */
owesYouOtherCurrencies: number, 
/**
 * What the business owes them.
 */
youOwe: string, 
/**
 * How many more items the business owes them for in other currencies.
 */
youOweOtherCurrencies: number, 
/**
 * Of either, what is past due, and on how many items.
 */
overdue: string, overdueCount: number, 
/**
 * How many more items are past due in other currencies.
 */
overdueOtherCurrencies: number, 
/**
 * Credits of theirs waiting to be set against something, as a positive figure.
 */
credit: string, 
/**
 * How many more credits wait in other currencies.
 */
creditOtherCurrencies: number, salesThisYear: string, 
/**
 * How many more documents sold to them this year are in other currencies.
 */
salesOtherCurrencies: number, purchasesThisYear: string, 
/**
 * How many more documents bought from them this year are in other currencies.
 */
purchasesOtherCurrencies: number, };

export type ContactPageView = { contact: ContactSummary, currency: CommodityView, tiles: ContactTiles, openItems: Array<OpenItemView>, documents: Array<InvoiceSummary>, payments: Array<PaymentSummary>, };

export type PaymentsQuery = { 
/**
 * Received or refunded to customers, or paid to or refunded by suppliers and employees.
 */
side?: InvoiceSide, 
/**
 * One contact's, by id.
 */
contact?: string, 
/**
 * Words to find in the contact's name, the number or the description.
 */
search: string, 
/**
 * Only those with money not yet set against anything.
 */
unallocated: boolean, 
/**
 * The first payment to send, counting from 0 among those listed.
 */
offset: number, 
/**
 * How many to send from there; leave out for every one.
 */
limit?: number, };

export type SettledView = { allocation: string, transaction: string, invoice: string | null, kind: OpenItemKind, number: string, date: string, amount: string, };

export type PaymentSummary = { transaction: string, kind: PaymentKind, date: string, contact: string | null, contactName: string, number: string, description: string, 
/**
 * The money account it went through.
 */
account: AccountRef | null, 
/**
 * The receivable or payable account's currency.
 */
currency: CommodityView, 
/**
 * What it put through that account, as positive decimal text.
 */
amount: string, settled: Array<SettledView>, 
/**
 * What is not yet set against anything, as positive decimal text.
 */
unallocated: string, };

export type PaymentTiles = { receivedThisMonth: string, receivedOtherCurrencies: number, paidThisMonth: string, paidOtherCurrencies: number, 
/**
 * Payments with something not yet set against anything, and how much.
 */
unallocatedCount: number, unallocated: string, 
/**
 * How many more there are in other currencies.
 */
unallocatedOtherCurrencies: number, };

export type PaymentsView = { currency: CommodityView, tiles: PaymentTiles, 
/**
 * How many payments the list holds: those the side and the words keep.
 */
matchCount: number, 
/**
 * The position of the first payment sent, among those listed.
 */
offset: number, 
/**
 * The payments from there, newest first, as many as were asked for.
 */
payments: Array<PaymentSummary>, };

export type BillDraft = { 
/**
 * The supplier: a contact's id, one of its numbers, or its name. Leave empty to take the
 * contact the document names, or to make one by that name.
 */
supplier: string, 
/**
 * The expense account, by id or path.
 */
account: string, 
/**
 * The tax code its tax is under, by id or code. Leave empty where its whole total is the
 * cost, as US sales tax paid on a purchase is.
 */
taxCode: string, 
/**
 * Where the document is in another currency than the expense account: what one unit of the
 * document's currency is worth in the account's, as decimal text. Leave out or empty for the
 * rate the price list gives on the day.
 */
rate?: string, };

export type InvoiceFormat = "pdf" | "factur_x" | "xrechnung";

export type InvoiceFileQuery = { 
/**
 * The document, by id or number.
 */
id: string, format: InvoiceFormat, };

export type InvoiceFileView = { 
/**
 * The name to offer it under, such as `INV-2027-0012.pdf`.
 */
fileName: string, mediaType: string, 
/**
 * The file, in base64.
 */
content: string, };

export type SaveInvoiceFile = { 
/**
 * The document, by id or number.
 */
id: string, format: InvoiceFormat, };

export type SavedInvoiceFile = { 
/**
 * The business document.
 */
id: string, 
/**
 * The copy kept, a filed document whose original is the file.
 */
copy: string, fileName: string, mediaType: string, };

export type TemplateKind = "invoice";

export type TemplateFile = { fileName: string, content: string, };

export type SetTemplate = { kind: TemplateKind, template?: TemplateFile, };

export type TemplateSet = { kind: TemplateKind, 
/**
 * The file the book's own template came from; none for the one Grev comes with.
 */
fileName: string | null, };

export type TemplateQuery = { kind: TemplateKind, };

export type OwnTemplate = { fileName: string, addedAt: string, content: string, };

export type TemplateView = { kind: TemplateKind, 
/**
 * The book's own, where it keeps one; documents are then set with it.
 */
own: OwnTemplate | null, 
/**
 * The template Grev comes with, to save and start one from; empty where this engine
 * has no printer.
 */
builtIn: string, };

export type JobLink = { id: string, number: string, name: string, };

export type SaveJob = { 
/**
 * The job to change; leave out for a new one.
 */
id?: string, 
/**
 * The customer or supplier it is for: an id, one of its numbers, or its name. A job is
 * for one contact for life.
 */
contact: string, 
/**
 * Its number; empty for the next the job series gives.
 */
number: string, name: string, 
/**
 * The customer's own reference for it, such as their project number.
 */
reference: string, 
/**
 * What an hour, or whatever its lines count, is charged at, as decimal text; empty for
 * none. A line for the job typed with no price takes it.
 */
rate: string, notes: string, 
/**
 * Whether new documents and costs may name it.
 */
open: boolean, };

export type JobRef = { id: string, };

export type JobsQuery = { 
/**
 * Only one contact's: an id, one of its numbers, or its name.
 */
contact?: string, 
/**
 * Closed jobs too.
 */
closed: boolean, 
/**
 * Words to find in the number, the name, the reference or the contact's name.
 */
search: string, };

export type JobFigures = { income: string, costs: string, 
/**
 * Income less costs.
 */
margin: string, 
/**
 * How many of its documents are in another currency, and so not in these figures.
 */
otherCurrencies: number, };

export type JobSummary = { id: string, number: string, name: string, contact: string, contactName: string, reference: string, 
/**
 * As decimal text, in the contact's currency; empty for none.
 */
rate: string, open: boolean, figures: JobFigures, 
/**
 * How many of its costs wait to be charged on.
 */
costsWaiting: number, };

export type JobTiles = { 
/**
 * How many jobs are open.
 */
open: number, 
/**
 * How many are closed, which are listed only when asked for.
 */
closed: number, 
/**
 * How many costs wait to be charged on, in any currency.
 */
costsWaiting: number, 
/**
 * How many of those are for no job, and so are counted with none of the jobs.
 */
costsWithoutJob: number, };

export type JobsView = { 
/**
 * The book's currency, which each job's figures are in.
 */
currency: CommodityView, tiles: JobTiles, jobs: Array<JobSummary>, };

export type JobPage = { id: string, number: string, name: string, contact: ContactSummary, reference: string, rate: string, notes: string, open: boolean, 
/**
 * The book's currency, which the figures are in.
 */
currency: CommodityView, figures: JobFigures, 
/**
 * Its documents, newest first: those it is named on, and those with a line for it.
 */
documents: Array<InvoiceSummary>, 
/**
 * Its costs waiting to be charged on.
 */
costsWaiting: Array<CostView>, 
/**
 * How many documents and lines name it: one that something names cannot be deleted.
 */
uses: number, };

export type CostsQuery = { 
/**
 * Only those to charge on to one customer, by id.
 */
contact?: string, 
/**
 * Only those for one job, by id.
 */
job?: string, 
/**
 * Only those in one currency, by code.
 */
currency?: string, };

export type CostView = { 
/**
 * The line, by id.
 */
line: string, bill: InvoiceLink, supplierName: string, 
/**
 * The customer it is to be charged on to.
 */
contact: ContactLink, job: JobLink | null, description: string, quantity: string, unit: string, 
/**
 * What it cost, before tax, as decimal text in its currency.
 */
net: string, currency: CommodityView, };

export type CostsView = { costs: Array<CostView>, };

export type IssuedQuote = { id: string, number: string, };

export type RepeatInvoice = { 
/**
 * The invoice to repeat, a draft or an issued one, or a template, by id or number.
 */
id: string, 
/**
 * The first date an invoice is made on, as YYYY-MM-DD. Empty for one period after the
 * invoice's own date, or for a template, where its schedule starts.
 */
startsOn: string, repeat: RepeatView, 
/**
 * Whether each invoice is issued at once, or left as a draft to look over first.
 */
issue: boolean, 
/**
 * Whether each is made when it falls due without asking, when the book opens, or only
 * when entered from the Schedules screen.
 */
entry: ScheduleEntryKind, 
/**
 * How many days before its date each falls due.
 */
daysAhead: number, 
/**
 * Whether it is on.
 */
enabled: boolean, };

export type RepeatedInvoice = { schedule: string, template: string, };

export type EditSecurity = { id: string, 
/**
 * Every detail as it is to be.
 */
security: SecurityInput, };

export type SecurityRef = { id: string, };

export type SetPrice = { 
/**
 * What is priced: a security or a currency, by id, by code, or as `EXCHANGE:CODE`.
 */
commodity: string, 
/**
 * The currency it is priced in, by id or code. Leave out for the book's currency.
 */
currency?: string, date: string, 
/**
 * The price as canonical decimal text, such as `187.45`: what one whole unit is worth.
 */
price: string, 
/**
 * When changing a price: the one it takes the place of, which goes.
 */
replaces?: string, };

export type PriceIds = { ids: Array<string>, };

export type PriceFileInput = { fileName: string, 
/**
 * The file's bytes, in base64.
 */
content: string, 
/**
 * How to read it. Leave out to have a layout proposed.
 */
layout?: PriceLayoutView, 
/**
 * What every line prices, where the file does not say: a security or currency, by id or
 * code.
 */
commodity?: string, 
/**
 * What every price is in, where the file does not say: a currency, by id or code. The
 * book's currency if left out.
 */
currency?: string, 
/**
 * The order the person writes dates in, for a file that leaves it open.
 */
usualDateOrder?: DateOrder, };

export type PriceLayoutView = { 
/**
 * A text encoding's label, such as `windows-1252`, or empty to work it out.
 */
encoding: string, 
/**
 * What separates the columns: `,`, `;`, a tab or `|`.
 */
delimiter: string, 
/**
 * Lines before the first row.
 */
skip: number, 
/**
 * Whether the first row names the columns.
 */
header: boolean, date: number | null, dateOrder: DateOrder, price: number | null, decimal: DecimalMark, 
/**
 * What each line prices, by symbol or identifier, where the file says.
 */
symbol: number | null, 
/**
 * What each price is in, by currency code, where the file says.
 */
currency: number | null, };

export type PricePreview = { 
/**
 * The layout given, or the one proposed.
 */
layout: PriceLayoutView, 
/**
 * Whether the layout says where the dates and prices are. Until it does, nothing is read.
 */
complete: boolean, 
/**
 * False when the dates could be read day first or month first, and the order was a guess.
 */
dateOrderCertain: boolean, 
/**
 * The column names from the header row, or nothing when the file has none.
 */
header: Array<string>, 
/**
 * The first rows, as written.
 */
rows: Array<Array<string>>, 
/**
 * How many columns the widest row has.
 */
columns: number, 
/**
 * The first of the prices it would bring in.
 */
prices: Array<PricePreviewLine>, 
/**
 * How many prices it would bring in.
 */
count: number, 
/**
 * Lines that would not come in, and why.
 */
problems: Array<PriceFileProblem>, };

export type PricePreviewLine = { 
/**
 * The line of the file it is on, counting from 1.
 */
line: number, date: string, commodity: CommodityView, currency: CommodityView, price: string, };

export type PriceFileProblem = { 
/**
 * The line of the file it is on, counting from 1.
 */
line: number, 
/**
 * Why it would not come in: `prices.line_date`, `prices.line_price`,
 * `prices.line_commodity`, `prices.line_currency`, `prices.line_same` or
 * `prices.no_commodity`.
 */
code: string, 
/**
 * What the line has where the trouble is.
 */
text: string, };

export type PriceSourceView = "typed" | "file" | "ecb" | "eodhd" | "gnucash";

export type PriceView = { id: string, commodity: CommodityView, currency: CommodityView, date: string, 
/**
 * The price as decimal text: exact where it ends within twelve places, rounded to them
 * otherwise.
 */
price: string, 
/**
 * Whether `price` is exact.
 */
exact: boolean, source: PriceSourceView, };

export type SecurityView = { commodity: CommodityView, exchange: string, identifier: string, quoteSymbol: string, quoteCurrency: string, fetch: boolean, 
/**
 * The accounts that hold it.
 */
accounts: Array<AccountRef>, latest: PriceView | null, 
/**
 * How many prices it has.
 */
prices: number, 
/**
 * Whether it can be deleted: no account holds it and no price names it.
 */
deletable: boolean, };

export type SecuritiesView = { securities: Array<SecurityView>, };

export type PriceListView = { baseCurrency: CommodityView, 
/**
 * Securities first, by code, then currencies.
 */
entries: Array<PriceListEntry>, };

export type PriceListEntry = { commodity: CommodityView, exchange: string, 
/**
 * Its latest price, in the book's currency where it has one there, else in any.
 */
latest: PriceView | null, 
/**
 * How many prices it has, in every currency.
 */
count: number, };

export type PriceHistoryQuery = { 
/**
 * The security or currency, by id, by code, or as `EXCHANGE:CODE`.
 */
commodity: string, 
/**
 * Only its prices in this currency, by id or code.
 */
currency?: string, from?: string, to?: string, };

export type PriceHistoryView = { commodity: CommodityView, exchange: string, 
/**
 * Newest first. On a day with prices from several sources, the one taken comes first.
 */
prices: Array<PriceView>, 
/**
 * The currencies it has prices in.
 */
currencies: Array<CommodityView>, };

export type TradeKind = "buy" | "sell" | "dividend" | "reinvest" | "return_of_capital" | "opening" | "move" | "split" | "merger" | "spin_off";

export type TradeInput = { kind: TradeKind, date: string, 
/**
 * The account holding the security, by id or path.
 */
account: string, 
/**
 * How many shares, for every kind but a dividend and a return of capital.
 */
shares?: string, 
/**
 * The price of one share. Give this or `total`.
 */
price?: string, 
/**
 * The money the shares cost or brought before fees; a dividend's amount before tax; the
 * capital returned; what shares held before the book began cost.
 */
total?: string, 
/**
 * Fees and commission: added to a purchase's cost, taken from a sale's proceeds.
 */
fees?: string, 
/**
 * The account the money comes from or goes to, by id or path; for an opening position, the
 * equity account it is set against.
 */
cash?: string, 
/**
 * For a dividend, paid out or reinvested: the income account.
 */
income?: string, 
/**
 * For a dividend: tax withheld from it, and the account it goes to.
 */
withheld?: string, withheldAccount?: string, 
/**
 * For a move: the account the shares go to.
 */
toAccount?: string, 
/**
 * For an opening position: when the shares were bought, where that was before the trade's
 * date. Their lot keeps it, for how long they have been held.
 */
acquired?: string, 
/**
 * For a split: how many new shares for how many old, as whole numbers: 2 for 1, or 1 for 5
 * in a reverse split.
 */
ratioNew?: string, ratioOld?: string, 
/**
 * For a spin-off: the percentage of what the shares cost that passes to the new shares.
 */
costShare?: string, 
/**
 * For a sale from an account that chooses its lots: how many shares from which lots.
 */
lots: Array<LotChoiceInput>, 
/**
 * The transaction's description. Left out, one is made from the trade.
 */
description?: string, memo?: string, };

export type LotChoiceInput = { 
/**
 * The lot, by the split that bought it.
 */
lot: string, shares: string, };

export type EditTrade = { 
/**
 * The trade's transaction.
 */
id: string, trade: TradeInput, };

export type TradePreviewQuery = { trade: TradeInput, 
/**
 * When changing a trade, its transaction: it is left out of the lots the preview works
 * from.
 */
editing?: string, };

export type TradePreviewView = { description: string, currency: CommodityView, security: CommodityView, 
/**
 * The transaction's splits.
 */
splits: Array<TradeSplitView>, 
/**
 * For a sale, or a split or merger paying cash: each lot it takes shares from, with what
 * they cost and brought.
 */
parts: Array<TradePartView>, 
/**
 * For a move, a merger or a spin-off: each lot as it arrives in the other account, keeping
 * the date it was bought and carrying its cost.
 */
carried: Array<TradePartView>, 
/**
 * The security those lots are of: the same for a move, the new one for a merger or a
 * spin-off.
 */
into: CommodityView | null, 
/**
 * For a sale: what it brings after fees, what the shares cost, and the difference.
 */
proceeds: string | null, cost: string | null, gain: string | null, 
/**
 * The account's shares before and after.
 */
heldBefore: string, heldAfter: string, 
/**
 * How the account works out cost.
 */
method: CostBasis, 
/**
 * The account's open lots before the trade, for choosing which a sale takes from.
 */
openLots: Array<OpenLotView>, 
/**
 * What stands in the trade's way, or would follow from it: `trade.more_than_held` and
 * `trade.choices_unmet` stop it being entered; `trade.later_short` says a later sale would
 * then sell more than is held, and `trade.wash_sale` that, under the United States' rules,
 * a loss and a purchase within thirty days of it may make a wash sale.
 */
warnings: Array<string>, };

export type TradeSplitView = { account: AccountRef, 
/**
 * The shares it moves, for an account holding the security.
 */
shares: string | null, 
/**
 * In the trade's currency, debits positive.
 */
amount: string, };

export type TradePartView = { 
/**
 * The lot, by the split that bought it; `null` for shares beyond what is held.
 */
lot: string | null, acquired: string | null, shares: string, cost: string, 
/**
 * For a sale: what these shares bring, and the gain.
 */
proceeds: string | null, gain: string | null, 
/**
 * Under the United States' rules, for a sale: how long they were held.
 */
term: Term | null, };

export type OpenLotView = { lot: string, acquired: string, shares: string, cost: string, currency: CommodityView, };

export type TradeDraftQuery = { id: string, };

export type TradeDraftView = { id: string, trade: TradeInput, 
/**
 * Whether the transaction was changed in the register after it was entered as a trade, so
 * that saving the trade again would undo those changes.
 */
edited: boolean, };

export type CostBasis = "fifo" | "lifo" | "average" | "chosen";

export type TaxRules = "none" | "us";

export type AccountTax = "taxable" | "deferred" | "exempt";

export type AccountRole = "none" | "gains";

export type InvestmentSettingsInput = { 
/**
 * How accounts work out cost unless they say otherwise.
 */
costBasis: CostBasis, taxRules: TaxRules, 
/**
 * Accounts to change at the same time, so that one undo takes back the lot.
 */
accounts: Array<AccountInvestingInput>, };

export type AccountInvestingInput = { 
/**
 * The account, by id or path.
 */
account: string, 
/**
 * Its own way of working out cost; leave out to take the book's.
 */
costBasis?: CostBasis, tax: AccountTax, role: AccountRole, };

export type InvestmentSettingsView = { costBasis: CostBasis, taxRules: TaxRules, 
/**
 * Every account holding a security, and every income account marked as a gains account.
 */
accounts: Array<AccountInvestingView>, };

export type AccountInvestingView = { account: AccountRef, 
/**
 * Its own way of working out cost, or `null` to take the book's.
 */
costBasis: CostBasis | null, tax: AccountTax, role: AccountRole, };

export type HoldingsView = { holdings: Array<HoldingView>, 
/**
 * What the lots could not follow exactly.
 */
problems: Array<LotProblemView>, };

export type HoldingView = { account: AccountRef, security: CommodityView, shares: string, 
/**
 * What the shares held cost, where it is all in one currency.
 */
cost: string | null, currency: CommodityView | null, 
/**
 * The latest price, in the cost's currency where there is one.
 */
price: PriceView | null, 
/**
 * The shares at that price, in its currency.
 */
value: string | null, 
/**
 * Value less cost, where both are in one currency.
 */
gain: string | null, method: CostBasis, 
/**
 * How many lots it holds.
 */
lots: number, };

export type LotsQuery = { 
/**
 * One account, by id or path; leave out for every account.
 */
account?: string, };

export type LotsView = { lots: Array<LotView>, sales: Array<SaleView>, problems: Array<LotProblemView>, };

export type LotView = { 
/**
 * The split that bought it.
 */
id: string, account: AccountRef, security: CommodityView, acquired: string, 
/**
 * The transaction that brought it into this account, and its date.
 */
opened: string, openedOn: string, shares: string, cost: string, left: string, leftCost: string, currency: CommodityView, closed: string | null, };

export type SaleView = { 
/**
 * The sale's transaction.
 */
transaction: string, date: string, account: AccountRef, security: CommodityView, 
/**
 * The lot, by the split that bought it; `null` for shares beyond what was held, or capital
 * returned beyond cost.
 */
lot: string | null, acquired: string | null, shares: string, proceeds: string, currency: CommodityView, cost: string, costCurrency: CommodityView, 
/**
 * Proceeds less cost, where both are in one currency.
 */
gain: string | null, 
/**
 * Under the United States' rules: how long the shares were held, and whether a purchase
 * within thirty days may make the loss a wash sale.
 */
term: Term | null, wash: WashView | null, };

export type LotProblemView = { 
/**
 * `lots.short`, `lots.choice_unmet`, `lots.currencies`, `lots.gains_unshared`,
 * `lots.negative_cost` or `lots.cost_without_shares`.
 */
code: string, transaction: string, account: AccountRef | null, 
/**
 * For shares sold beyond what was held: how many.
 */
shares: string | null, };

export type MarkTrade = { 
/**
 * The transaction.
 */
id: string, kind: MarkKind, 
/**
 * For a split: new shares for old. Left out, the shares before and after give it.
 */
ratioNew?: string, ratioOld?: string, 
/**
 * For a spin-off: the percentage of the cost that passes. Left out, the value that left
 * the old shares' account is what passes.
 */
costShare?: string, };

export type MarkKind = "split" | "merger" | "spin_off" | "move" | "none";

export type Term = "short" | "long";

export type WashView = { 
/**
 * How many of the shares sold the purchases replace.
 */
replaced: string, 
/**
 * The part of the loss that may not be allowed.
 */
disallowed: string, replacements: Array<WashReplacementView>, };

export type WashReplacementView = { account: AccountRef, 
/**
 * The lot, by the split that bought it.
 */
lot: string, acquired: string, shares: string, };

export type InvestmentsQuery = { 
/**
 * The day, as YYYY-MM-DD. Left out, today.
 */
asOf?: string, 
/**
 * Whether holdings sold in full are listed too.
 */
showSold: boolean, };

export type InvestmentsView = { asOf: string, 
/**
 * The currency the totals and tiles are in: the book's.
 */
currency: CommodityView, 
/**
 * The first day of the financial year the day falls in.
 */
yearBegan: string, tiles: InvestmentTiles, 
/**
 * The holdings, by the account they are under, such as a brokerage, in the chart's order.
 */
groups: Array<InvestmentGroup>, total: InvestmentTotal, 
/**
 * What needs looking at.
 */
attention: Array<InvestmentAttention>, 
/**
 * Holdings valued in another currency than the book's, left out of the totals until
 * totals in one currency arrive.
 */
leftOut: Array<LeftOut>, };

export type InvestmentTiles = { 
/**
 * What the holdings and the cash beside them are worth on the day, and were worth at the
 * end of the day before the financial year began.
 */
value: string, valueBefore: string, 
/**
 * What the shares held cost.
 */
cost: string, 
/**
 * Value less cost, of the shares held.
 */
unrealized: string, 
/**
 * Gains taken this financial year, as the lots work them out.
 */
realized: string, 
/**
 * Dividends and other income the holdings paid this financial year, reinvested or not.
 */
income: string, 
/**
 * This financial year's return, time-weighted and money-weighted (the person's own), as
 * decimal percentages to one place; `null` where it cannot be worked out.
 */
timeWeighted: string | null, moneyWeighted: string | null, };

export type InvestmentGroup = { 
/**
 * The account they are under; `null` for holdings at the top of the chart.
 */
account: AccountRef | null, 
/**
 * What that account holds itself, in the book's currency: a brokerage's cash. `null` where
 * it holds none.
 */
cash: string | null, rows: Array<InvestmentRow>, 
/**
 * The group's value, its cash included, cost and gain, in the book's currency; `null`
 * where nothing in it is valued in that currency.
 */
value: string | null, cost: string | null, gain: string | null, };

export type InvestmentRow = { account: AccountRef, security: CommodityView, shares: string, 
/**
 * The latest price on or before the day.
 */
price: PriceView | null, 
/**
 * Said beside the price: there is none, or none for more than five working days.
 */
priceStatus: PriceStatus | null, 
/**
 * The currency its value is in: its price's.
 */
currency: CommodityView | null, value: string | null, 
/**
 * What the shares held cost, where that is in the value's currency.
 */
cost: string | null, gain: string | null, 
/**
 * Gain over cost, as a decimal percentage to one place.
 */
gainPercent: string | null, 
/**
 * Its value's part of the whole, as a decimal percentage to one place; `null` where it is
 * left out of the totals.
 */
share: string | null, };

export type PriceStatus = "missing" | "old";

export type InvestmentTotal = { value: string, cost: string, gain: string, 
/**
 * Gain over cost, as a decimal percentage to one place.
 */
gainPercent: string | null, };

export type InvestmentAttention = { 
/**
 * `price.missing`, `price.old`, `lots.short`, `tax.wash_sale` or `gains.differ`.
 */
code: string, security: CommodityView | null, account: AccountRef | null, 
/**
 * The day it concerns: the latest price's, or the sale's.
 */
date: string | null, 
/**
 * For `tax.wash_sale`: how many sales this financial year may be wash sales.
 */
count: number, 
/**
 * For `gains.differ`: the gain GnuCash posted, and the one the lots give, in `currency`.
 */
posted: string | null, worked: string | null, currency: CommodityView | null, 
/**
 * The transaction it concerns: the sale.
 */
transaction: string | null, };

export type SecurityPageQuery = { 
/**
 * The security, by id, symbol, or EXCHANGE:SYMBOL.
 */
security: string, 
/**
 * The day, as YYYY-MM-DD. Left out, today.
 */
asOf?: string, };

export type SecurityPageView = { security: SecurityView, asOf: string, 
/**
 * The currency its figures are in: its prices', else what it cost, else the book's.
 */
currency: CommodityView, 
/**
 * Its shares held in every account, and what they are worth and cost.
 */
shares: string, price: PriceView | null, value: string | null, cost: string | null, unrealized: string | null, 
/**
 * Every gain taken, as the lots work them out.
 */
realized: string, 
/**
 * Every dividend and other income it paid.
 */
income: string, 
/**
 * Its returns over each period its holdings span.
 */
returns: Array<PeriodReturn>, 
/**
 * Its prices in `currency`, oldest first: one a day, the strongest source's.
 */
prices: Array<PricePoint>, 
/**
 * The lots held, oldest first.
 */
lots: Array<SecurityLot>, 
/**
 * Every part of every sale, as the lots give them.
 */
sales: Array<SaleView>, 
/**
 * Its newest trades and income, newest first.
 */
trades: Array<SecurityTrade>, 
/**
 * How many there are in all.
 */
tradeCount: number, 
/**
 * The accounts that hold it, each with how it works out cost.
 */
accounts: Array<AccountInvestingView>, };

export type PricePoint = { date: string, 
/**
 * As decimal text, rounded to twelve places where it does not end within them.
 */
price: string, };

export type SecurityLot = { 
/**
 * The lot, by the split that bought it.
 */
lot: string, account: AccountRef, acquired: string, 
/**
 * What is left of it, and what that cost.
 */
shares: string, cost: string, currency: CommodityView, 
/**
 * What one share of it cost, as decimal text rounded to four places.
 */
costPerShare: string | null, 
/**
 * Its shares at the day's price, where that is in its cost's currency, and the gain.
 */
value: string | null, gain: string | null, 
/**
 * Under the United States' rules: how long it has been held.
 */
term: Term | null, };

export type SecurityTrade = { transaction: string, date: string, account: AccountRef, 
/**
 * What it was entered or marked as.
 */
kind: TradeKind | null, description: string, 
/**
 * The shares it moved in or out.
 */
shares: string, 
/**
 * What those shares were worth, debits positive, in `currency`: the transaction's.
 */
value: string, 
/**
 * Income it brought, such as a dividend's.
 */
income: string | null, currency: CommodityView, };

export type ReturnPeriod = "year" | "one_year" | "three_years" | "five_years" | "ten_years" | "all";

export type PeriodReturn = { period: ReturnPeriod, 
/**
 * The first day counted, and the last.
 */
from: string, to: string, 
/**
 * Time-weighted and money-weighted, over the whole period and, for one longer than a
 * year, per year, as decimal percentages to one place.
 */
timeWeighted: string | null, timeWeightedPerYear: string | null, moneyWeighted: string | null, moneyWeightedPerYear: string | null, 
/**
 * What the holdings were worth at the end of the day before and of the last day, and the
 * money that came in and went out between.
 */
startValue: string, endValue: string, moneyIn: string, moneyOut: string, };

export type PerformanceQuery = { 
/**
 * One account, by id or path.
 */
account?: string, 
/**
 * One security, by id or symbol, in every account that holds it.
 */
security?: string, 
/**
 * The day, as YYYY-MM-DD. Left out, today.
 */
asOf?: string, };

export type PerformanceView = { asOf: string, currency: CommodityView, periods: Array<PeriodReturn>, 
/**
 * Holdings in another currency, left out of every holding's returns.
 */
leftOut: Array<LeftOut>, };

export type OverviewInvestments = { value: string, valueBefore: string, };

export type OverviewBusiness = { 
/**
 * Owed to the business, and of that what is past due.
 */
owedToYou: string, 
/**
 * How many more documents are owed to the business in other currencies, which the amounts
 * leave out.
 */
owedToYouOtherCurrencies: number, overdue: string, 
/**
 * Owed by the business; of that what is past due, and what falls due within seven days,
 * not yet overdue.
 */
youOwe: string, 
/**
 * How many more documents the business owes for in other currencies.
 */
youOweOtherCurrencies: number, youOweOverdue: string, dueSoon: string, };

export type PriceFetchQuery = { 
/**
 * Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
 */
today?: string, };

export type PriceFetchPlan = { 
/**
 * The last day asked for, as YYYY-MM-DD.
 */
today: string, 
/**
 * The securities whose prices are wanted, each from the day after its latest.
 */
securities: Array<FetchSecurity>, 
/**
 * The currencies whose rates against the euro are wanted, each from the day after its
 * latest. Empty where the book keeps one currency.
 */
rates: Array<FetchRate>, };

export type FetchSecurity = { security: CommodityView, 
/**
 * Its symbol at EODHD, such as `NWT.US`: the one it was given, or its code with its
 * exchange's.
 */
symbol: string, 
/**
 * What EODHD gives its prices in, by code: such as `GBX`, for pence, which are kept as
 * pounds.
 */
quotedIn: string, 
/**
 * The currency its prices are kept in, by code.
 */
currency: string, 
/**
 * The first day asked for, as YYYY-MM-DD.
 */
from: string, };

export type FetchRate = { 
/**
 * A currency whose rate against the euro is wanted.
 */
currency: CommodityView, 
/**
 * The first day asked for, as YYYY-MM-DD.
 */
from: string, };

export type AddFetchedPrices = { prices: Array<FetchedPrice>, };

export type FetchedPrice = { 
/**
 * What is priced, by id or code. A currency the book lacks is added, such as the euro
 * that exchange rates are given against.
 */
commodity: string, 
/**
 * What it is priced in, by id or code. A currency the book lacks is added.
 */
currency: string, date: string, 
/**
 * As canonical decimal text, such as `187.45`.
 */
price: string, 
/**
 * Where it came from: `ecb` or `eodhd`.
 */
source: PriceSourceView, };

export type FetchSettings = { 
/**
 * Whether prices are fetched at all.
 */
on: boolean, 
/**
 * Whether the European Central Bank's exchange rates are fetched too.
 */
rates: boolean, 
/**
 * Whether prices are fetched when the book opens, at most once a day.
 */
onOpen: boolean, 
/**
 * The last day prices were fetched, as YYYY-MM-DD.
 */
last: string | null, };

export type FetchSettingsView = { settings: FetchSettings, 
/**
 * The keychain the key is kept in, as people know it, such as Windows Credential
 * Manager.
 */
keyStore: string, 
/**
 * Whether a key is saved there.
 */
keySaved: boolean, 
/**
 * Whether the keychain could not be reached, and why, in words.
 */
keyProblem: string | null, 
/**
 * What the last fetch since the program started did, whether asked for or made when the
 * book opened.
 */
lastReport: FetchReport | null, };

export type FetchReport = { 
/**
 * The last day asked for, as YYYY-MM-DD.
 */
day: string, 
/**
 * How many securities' prices were asked for, and how many currencies' rates.
 */
securities: number, currencies: number, 
/**
 * How many prices and how many rates were stored.
 */
prices: number, rates: number, 
/**
 * What went wrong, by what it was about.
 */
problems: Array<FetchProblem>, };

export type FetchProblem = { 
/**
 * What it was about: a security's symbol, a currency's code, or a service, such as
 * `EODHD`.
 */
about: string, 
/**
 * The problem, as a code the interface puts into words, such as `fetch.limit`.
 */
code: string, 
/**
 * More about it, by name, such as `seconds` to wait.
 */
details: { [key in string]: string }, };

export type SymbolFound = { 
/**
 * Its symbol at EODHD, such as `NWT.US`.
 */
symbol: string, name: string, 
/**
 * Where EODHD says it is listed, such as `US` or `LSE`.
 */
exchange: string, 
/**
 * What it is, as EODHD says: Common Stock, ETF, Fund.
 */
kind: string, 
/**
 * The currency EODHD gives its prices in, such as `USD` or `GBX`.
 */
currency: string, isin: string, };

export type InvestmentReportKind = "portfolio" | "lots" | "realized-gains" | "price-history" | "cost-basis" | "performance";

export type InvestmentReportQuery = { report: InvestmentReportKind, 
/**
 * Dates by name, as a statement's. The portfolio's dates are those its gains, income and
 * returns cover, and what is held is as of the last; the lots and the performance are as
 * of the last day; the price history and the cost basis history cover the dates. Left out
 * with `from` and `to`: this financial year, today, or for the cost basis history,
 * everything up to today.
 */
preset?: DatePreset, 
/**
 * Dates given outright, as YYYY-MM-DD, in place of a preset.
 */
from?: string, to?: string, 
/**
 * For the realized gains: the tax year, by the year it begins in, as the book's financial
 * year starts. Left out, the year today falls in.
 */
year?: number, 
/**
 * One account, by id or path: one holding, or an account above some, such as a brokerage,
 * for the holdings below it. For the cost basis history, the holding.
 */
account?: string, 
/**
 * One security, by id, symbol or EXCHANGE:SYMBOL, in every account that holds it. For the
 * price history, a security or a currency.
 */
security?: string, 
/**
 * For the price history: the currency its prices are in, by code. Left out, the book's
 * where it has prices in it.
 */
currency?: string, 
/**
 * Whether holdings sold in full, and lots used up, are shown too.
 */
sold: boolean, 
/**
 * For the realized gains: whether accounts outside tax, such as an IRA, are counted too.
 */
untaxed: boolean, 
/**
 * Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
 */
today?: string, };

export type InvestmentReportView = { report: InvestmentReportKind, 
/**
 * The dates it covers: from, left out where it is as of one day, and to.
 */
from: string | null, to: string, today: string, 
/**
 * The month and day the financial year starts on, as MM-DD.
 */
yearStart: string, 
/**
 * The currency its money is in: the book's, or a security's own where it is about one.
 */
currency: CommodityView, 
/**
 * What can be chosen: every account holding a security, in the chart's order, the
 * accounts above them, and every security and currency with prices, by code.
 */
accounts: Array<AccountRef>, securities: Array<CommodityView>, 
/**
 * The account and the security it is about, where one was asked for or is needed.
 */
account: AccountRef | null, security: CommodityView | null, 
/**
 * For the realized gains: the tax year, by the year it begins in.
 */
year: number | null, sold: boolean, untaxed: boolean, 
/**
 * Whether the book follows the United States' rules, which give each sale a term and list
 * possible wash sales.
 */
us: boolean, body: InvestmentReportBody, 
/**
 * Holdings left out of its totals, for want of a rate into its currency.
 */
leftOut: Array<LeftOut>, 
/**
 * What the lots could not follow exactly, among what it shows.
 */
problems: Array<LotProblemView>, };

export type InvestmentReportBody = { "type": "portfolio" } & PortfolioReport | { "type": "lots" } & LotsReport | { "type": "realizedGains" } & GainsReport | { "type": "priceHistory" } & PriceHistoryReport | { "type": "costBasis" } & CostBasisReport | { "type": "performance" } & PerformanceReport | { "type": "empty" };

export type PortfolioReport = { groups: Array<PortfolioGroup>, total: PortfolioFigures, };

export type PortfolioGroup = { 
/**
 * The account they are under, such as a brokerage; `null` for those at the top of the chart.
 */
account: AccountRef | null, 
/**
 * What that account holds itself on the last day, in the report's currency: a brokerage's
 * cash. Its value counts in the group's.
 */
cash: string | null, rows: Array<PortfolioRow>, total: PortfolioFigures, };

export type PortfolioRow = { account: AccountRef, security: CommodityView, exchange: string, 
/**
 * Held on the last day.
 */
shares: string, 
/**
 * The latest price on or before it, and what is wrong with it, if anything.
 */
price: PriceView | null, priceStatus: PriceStatus | null, 
/**
 * The currency its figures are in: the report's, or, where it has no rate into that, its
 * price's.
 */
currency: CommodityView | null, 
/**
 * Whether it is left out of the totals, for want of a rate.
 */
leftOut: boolean, figures: PortfolioFigures, };

export type PortfolioFigures = { 
/**
 * On the last day: what the shares are worth and cost, and the difference.
 */
value: string | null, cost: string | null, unrealized: string | null, 
/**
 * Over the dates: the gains taken, the income paid, the fees on trades, and the money that
 * came in and went out.
 */
realized: string | null, income: string | null, fees: string | null, moneyIn: string | null, moneyOut: string | null, 
/**
 * What they made over the dates: worth at the end, less worth at the start, less the money
 * that came in, plus the money that went out.
 */
totalReturn: string | null, timeWeighted: string | null, moneyWeighted: string | null, };

export type LotsReport = { holdings: Array<LotsHolding>, };

export type LotsHolding = { account: AccountRef, security: CommodityView, method: CostBasis, 
/**
 * The price on the last day that its lots' shares left are worth.
 */
price: PriceView | null, lots: Array<LotEntry>, 
/**
 * Parts of sales that came from no lot: shares sold beyond what was held, and capital
 * returned beyond what the shares had cost.
 */
unlotted: Array<LotSale>, };

export type LotEntry = { 
/**
 * The lot, by the split that bought it.
 */
lot: string, acquired: string, 
/**
 * The day it came into this account, where that was after it was acquired: a move, or a
 * position held from before the book began.
 */
cameIn: string | null, currency: CommodityView, 
/**
 * Acquired: the shares, what they cost, and what one cost, to four places.
 */
shares: string, cost: string, costPerShare: string | null, 
/**
 * Its sales, oldest first, and what they come to: the shares, what they brought, where it
 * is all in one currency, what they had cost, and the gain.
 */
sales: Array<LotSale>, sold: string, proceeds: string | null, soldCost: string, gain: string | null, 
/**
 * Left on the last day: the shares, what they cost, what they are worth at the day's
 * price, where that is in the lot's currency, the gain not yet taken, and, under the
 * United States' rules, the term they have been held for.
 */
left: string, leftCost: string, value: string | null, unrealized: string | null, term: Term | null, 
/**
 * The day its last share went.
 */
closed: string | null, };

export type LotSale = { transaction: string, date: string, shares: string, proceeds: string, currency: CommodityView, cost: string, costCurrency: CommodityView, gain: string | null, term: Term | null, wash: WashView | null, 
/**
 * What the lots say of the sale, as codes: `lots.choice_unmet`, `lots.currencies` or
 * `lots.gains_unshared`.
 */
warnings: Array<string>, };

export type GainsReport = { 
/**
 * Part I: held a year or less.
 */
short: GainsPart, 
/**
 * Part II: held more than a year.
 */
long: GainsPart, 
/**
 * Parts of sales not listed: shares sold beyond what was held, which have no date acquired,
 * and sales with no rate into the book's currency.
 */
unlisted: number, 
/**
 * The accounts left out as outside tax, where they were.
 */
untaxedAccounts: Array<AccountRef>, };

export type GainsPart = { rows: Array<GainsRow>, proceeds: string, cost: string, gain: string, 
/**
 * What possible wash sales may disallow, listed and not taken from the gain.
 */
disallowed: string, };

export type GainsRow = { transaction: string, account: AccountRef, security: CommodityView, shares: string, acquired: string, sold: string, proceeds: string, cost: string, 
/**
 * `W` where a purchase within thirty days may make the loss a wash sale, with the part of
 * the loss that may be disallowed. The gain is not adjusted.
 */
code: string | null, disallowed: string | null, gain: string, };

export type PriceHistoryReport = { commodity: CommodityView, exchange: string, 
/**
 * The currency the prices are in, and every currency it has prices in.
 */
currency: CommodityView, currencies: Array<CommodityView>, 
/**
 * One a day, the strongest source's, oldest first.
 */
prices: Array<PriceDay>, 
/**
 * The first and the last, the lowest and the highest, and the change from the first to the
 * last as a decimal percentage to one place.
 */
first: PriceDay | null, last: PriceDay | null, low: PriceDay | null, high: PriceDay | null, change: string | null, 
/**
 * The trades made in it over the dates, oldest first, each with what a share cost or
 * brought.
 */
trades: Array<PricedTrade>, };

export type PriceDay = { date: string, 
/**
 * As decimal text, rounded to twelve places where it does not end within them.
 */
price: string, exact: boolean, source: PriceSourceView, };

export type PricedTrade = { transaction: string, date: string, account: AccountRef, kind: TradeKind | null, description: string, 
/**
 * The shares it moved: in positive, out negative.
 */
shares: string, 
/**
 * What one share cost or brought, in `currency`: the trade's.
 */
price: string | null, currency: CommodityView, };

export type CostBasisReport = { 
/**
 * The currency its cost is counted in.
 */
currency: CommodityView, 
/**
 * What was held at the end of the day before the first date, where the dates begin after
 * the holding did.
 */
opening: CostOpening | null, steps: Array<CostStep>, 
/**
 * Over the dates: the shares in and out, the cost added and removed, and what sales brought
 * and gained.
 */
sharesIn: string, sharesOut: string, costAdded: string, costRemoved: string, proceeds: string, gain: string, 
/**
 * Whether some of its lots cost another currency, left out of these figures.
 */
otherCurrencies: boolean, };

export type CostOpening = { date: string, held: string, cost: string, costPerShare: string | null, };

export type CostStep = { transaction: string, date: string, account: AccountRef, kind: TradeKind | null, description: string, sharesIn: string | null, sharesOut: string | null, 
/**
 * Held after it.
 */
held: string, costAdded: string | null, costRemoved: string | null, 
/**
 * What the shares held after it cost, and what one cost, to four places.
 */
cost: string, costPerShare: string | null, 
/**
 * For a sale: what it brought, and the gain.
 */
proceeds: string | null, gain: string | null, };

export type PerformanceReport = { periods: Array<PerformanceLine>, 
/**
 * Each financial year the holdings span, newest first, the first and the last cut to the
 * days held and to the last day.
 */
years: Array<PerformanceLine>, };

export type PerformanceLine = { 
/**
 * For a period, which; `null` for a year.
 */
period: ReturnPeriod | null, from: string, to: string, 
/**
 * What the holdings were worth at the end of the day before and of the last day, the
 * money that came in and went out between, the income they paid, the gains taken, and
 * what they made: the end less the start, less money in, plus money out.
 */
startValue: string, endValue: string, moneyIn: string, moneyOut: string, income: string, realized: string, totalReturn: string, timeWeighted: string | null, timeWeightedPerYear: string | null, moneyWeighted: string | null, moneyWeightedPerYear: string | null, };

export type BusinessReportKind = "receivables-ageing" | "payables-ageing" | "contact-statement" | "sales-by-customer" | "purchases-by-supplier" | "sales-tax-by-jurisdiction" | "tax-by-code" | "job-profit" | "invoice-journal";

export type BusinessSort = "name" | "total" | "oldest";

export type BusinessReportQuery = { report: BusinessReportKind, 
/**
 * Dates by name, as a statement's. Ageing is as of the last day. Left out with `from` and
 * `to`: today for ageing; this financial year for the rest, but for job profit everything
 * up to today.
 */
preset?: DatePreset, 
/**
 * Dates given outright, as YYYY-MM-DD, in place of a preset.
 */
from?: string, to?: string, 
/**
 * For ageing: what an item's days are counted from.
 */
basis: AgeBasis, 
/**
 * For ageing and the reports by contact: the order of the rows.
 */
sort: BusinessSort, 
/**
 * For the statement, whose it is; for the journal, only their documents. By id, number or
 * name.
 */
contact?: string, 
/**
 * For the statement: which of the contact's accounts, what they owe or what they are owed.
 * Left out, what they owe where they are a customer. For the journal: one side only.
 */
side?: InvoiceSide, 
/**
 * For the journal: only documents taxed under this code, by id or code. Each document's
 * figures are then what was taxed under it and its tax, by tax point.
 */
taxCode?: string, 
/**
 * For the journal: only documents taxed at this rate, a jurisdiction, by id or code. Each
 * document's figures are then what was taxed at it and its tax, by tax point.
 */
jurisdiction?: string, 
/**
 * For the journal: only sales no tax was charged on, for this reason, rather than those
 * taxed under a code or at a rate. Each document's net is then what of it was not taxed for
 * that reason, by tax point.
 */
untaxed?: UntaxedRef, 
/**
 * For the journal: only documents with something under no tax code, sales and purchases
 * alike, and whoever they are with. Each document's net is then what of it is under none,
 * by tax point.
 */
noTaxCode: boolean, 
/**
 * For the journal: only documents for this job, by id, number or name.
 */
job?: string, 
/**
 * Today, as YYYY-MM-DD. Leave out for today by the computer's clock.
 */
today?: string, };

export type TaxLink = { id: string, code: string, name: string, };

export type BusinessReportView = { report: BusinessReportKind, 
/**
 * The dates it covers: from, left out where it is as of one day, or covers everything up
 * to the last; and to.
 */
from: string | null, to: string, today: string, 
/**
 * The month and day the financial year starts on, as MM-DD.
 */
yearStart: string, 
/**
 * The book's own currency.
 */
currency: CommodityView, basis: AgeBasis, sort: BusinessSort, 
/**
 * The contact asked for, as understood.
 */
contact: ContactSummary | null, side: InvoiceSide | null, taxCode: TaxLink | null, 
/**
 * The rate asked for, a jurisdiction, as understood.
 */
jurisdiction: TaxLink | null, 
/**
 * Why no tax was charged on the sales asked for, as understood.
 */
untaxed: UntaxedReason | null, 
/**
 * Whether it lists only what is under no tax code.
 */
noTaxCode: boolean, job: JobLink | null, body: BusinessReportBody, };

export type BusinessReportBody = { "type": "ageing" } & AgeingView | { "type": "statement" } & StatementReport | { "type": "byContact" } & ByContactReport | { "type": "salesTax" } & SalesTaxReport | { "type": "taxByCode" } & TaxByCodeReport | { "type": "jobProfit" } & JobProfitReport | { "type": "journal" } & JournalReport | { "type": "chooseContact" };

export type StatementReport = { contact: ContactSummary, side: InvoiceSide, 
/**
 * One for each of their accounts on that side with anything in it by the last day: the one
 * in their own currency first.
 */
accounts: Array<StatementAccount>, };

export type StatementAccount = { account: AccountRef, currency: CommodityView, 
/**
 * What was owed at the end of the day before the first.
 */
before: string, lines: Array<StatementLine>, 
/**
 * What was owed at the end of the last day.
 */
after: string, 
/**
 * What was open at the end of the last day, in ageing's five buckets by due date, and
 * credits waiting to be set against something, never more than nought.
 */
buckets: Array<string>, credit: string, };

export type StatementLine = { transaction: string, date: string, kind: OpenItemKind, 
/**
 * The document that holds it, by id, where one does.
 */
invoice: string | null, 
/**
 * The document's number, or the transaction's own.
 */
number: string, 
/**
 * What the transaction says, where it says more than whom it is with.
 */
description: string, 
/**
 * When a document asking for money fell due.
 */
due: string | null, 
/**
 * What it added to what was owed, or took off it.
 */
amount: string, 
/**
 * What was owed after it.
 */
balance: string, 
/**
 * What of it was still open at the end of the last day.
 */
open: string, };

export type ByContactReport = { side: InvoiceSide, 
/**
 * One for each currency, the book's own first.
 */
groups: Array<ByContactGroup>, };

export type ByContactGroup = { currency: CommodityView, rows: Array<ByContactRow>, total: ByContactRow, };

export type ByContactRow = { 
/**
 * `None` for the totals.
 */
contact: ContactLink | null, documents: number, net: string, tax: string, total: string, 
/**
 * For sales: the costs on bills and vouchers dated in the dates that are marked to charge
 * on to the customer, before tax, and the net less them. `None` on purchases.
 */
costs: string | null, margin: string | null, };

export type SalesTaxReport = { 
/**
 * One for each currency, the book's own first.
 */
groups: Array<SalesTaxGroup>, };

export type SalesTaxGroup = { currency: CommodityView, 
/**
 * Each rate tax was charged at, in the order of the codes it is part of.
 */
jurisdictions: Array<JurisdictionRow>, 
/**
 * What was sold with no tax charged, by why.
 */
untaxed: Array<UntaxedRow>, 
/**
 * What tax was charged on, each line once however many jurisdictions taxed it.
 */
taxable: string, 
/**
 * What was sold with no tax charged.
 */
untaxedTotal: string, 
/**
 * Everything sold: the two together.
 */
sales: string, 
/**
 * All the tax charged.
 */
tax: string, };

export type JurisdictionRow = { rate: TaxLink, 
/**
 * The rates it charged over the dates, in percent as decimal text, each once.
 */
percents: Array<string>, 
/**
 * What it taxed, and the tax.
 */
taxable: string, tax: string, documents: number, };

export type UntaxedRow = { reason: UntaxedReason, amount: string, documents: number, };

export type UntaxedReason = { "type": "exemption", reason: string, } | { "type": "code", code: TaxLink, } | { "type": "noCode" };

export type UntaxedRef = { "type": "exemption", reason: string, } | { "type": "code", code: string, } | { "type": "noCode" };

export type TaxByCodeReport = { 
/**
 * One for each currency, the book's own first.
 */
groups: Array<TaxByCodeGroup>, };

export type TaxByCodeGroup = { currency: CommodityView, rows: Array<TaxByCodeRow>, total: TaxByCodeRow, };

export type TaxByCodeRow = { 
/**
 * `None` for lines under no code, and for the totals.
 */
code: TaxLink | null, 
/**
 * Whether it is the totals.
 */
total: boolean, salesNet: string, salesTax: string, purchasesNet: string, purchasesTax: string, 
/**
 * Of the tax on purchases, what is reclaimed: kept in an account of its own rather than
 * counted as part of what they cost.
 */
reclaimed: string, };

export type JobProfitReport = { rows: Array<JobProfitRow>, total: JobProfitRow, 
/**
 * Documents in other currencies, left out of the figures.
 */
otherCurrencies: number, };

export type JobProfitRow = { 
/**
 * `None` for the totals.
 */
job: JobLink | null, contact: ContactLink | null, 
/**
 * Whether new documents and costs may still name it.
 */
open: boolean, 
/**
 * Invoices less credit notes, before tax.
 */
income: string, 
/**
 * Bills and vouchers less suppliers' credits, before tax.
 */
costs: string, margin: string, };

export type JournalReport = { 
/**
 * Whether each document's net and tax are its part under the tax code or jurisdiction
 * asked for, or what of it was not taxed, by tax point, rather than its own. Its total, and
 * what of it was settled and open, are always its own.
 */
byTax: boolean, 
/**
 * One for each currency, the book's own first.
 */
groups: Array<JournalGroup>, };

export type JournalGroup = { currency: CommodityView, rows: Array<JournalRow>, total: JournalTotals, };

export type JournalRow = { invoice: InvoiceLink, contact: ContactLink, 
/**
 * The day tax fell due on it: its date of supply, or its own date.
 */
taxPoint: string, net: string, tax: string, total: string, 
/**
 * What of it was set against payments and credits by the end of the last day, and what
 * was still open then.
 */
settled: string, open: string, };

export type JournalTotals = { documents: number, net: string, tax: string, total: string, settled: string, open: string, };

export type RemindersQuery = { 
/**
 * The day the letters would be dated, as YYYY-MM-DD: what is overdue at its end. Leave out
 * for today.
 */
on?: string, };

export type RemindersView = { on: string, 
/**
 * Each customer with something overdue, in each currency they owe it in, the longest
 * overdue first.
 */
due: Array<ReminderDue>, 
/**
 * Every reminder sent, the latest first.
 */
sent: Array<ReminderSent>, };

export type ReminderDue = { contact: ContactLink, currency: CommodityView, 
/**
 * The overdue documents, the longest overdue first.
 */
items: Array<OverdueItem>, total: string, 
/**
 * Credits of theirs in the currency waiting to be set against something, never more
 * than nought: worth setting against what is overdue before reminding them.
 */
credit: string, 
/**
 * 1 for a first reminder, 2 for a second, 3 for a final notice.
 */
level: number, 
/**
 * The latest reminder that listed any of these documents.
 */
last: ReminderSent | null, };

export type OverdueItem = { invoice: InvoiceLink, due: string, 
/**
 * How many days past due it is on the day.
 */
days: number, 
/**
 * What is still open on it.
 */
open: string, };

export type ReminderSent = { id: string, contact: ContactLink, date: string, level: number, currency: CommodityView, total: string, 
/**
 * How many documents it listed.
 */
items: number, 
/**
 * The letter as it was sent, a filed document.
 */
letter: string | null, };

export type SendReminder = { 
/**
 * The customer, by id, number or name.
 */
contact: string, 
/**
 * The currency of what is overdue, by code; leave out for the only one, or the
 * customer's own.
 */
currency?: string, 
/**
 * The day the letter is dated, as YYYY-MM-DD; leave out for today.
 */
on?: string, };

export type SentReminder = { id: string, 
/**
 * The letter kept, a filed document whose original is the file.
 */
copy: string, fileName: string, mediaType: string, level: number, };

export type StatementLetterQuery = { 
/**
 * The contact, by id, number or name.
 */
contact: string, side?: InvoiceSide, 
/**
 * Which of their accounts, by its currency's code; leave out for the one in their own
 * currency, or the first.
 */
currency?: string, preset?: DatePreset, from?: string, to?: string, today?: string, };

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
