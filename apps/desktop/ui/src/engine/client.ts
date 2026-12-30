// The interface's one way of reaching the accounting engine.
//
// Screens never talk to the database and hold no accounting rules. They send commands
// and ask queries through an `Engine`, and the engine answers. How the call travels is a
// `Transport`: the desktop app's own bridge in the shipped app, or HTTP to `grev serve`
// when the interface runs in an ordinary browser for development and tests.

import type {
  AccountsView,
  AccountUsesView,
  AgeingQuery,
  AgeingView,
  Answer,
  BackupsView,
  BookChanged,
  BookCheckView,
  BookPlaceView,
  BookView,
  BookWhereaboutsView,
  BringBackRequest,
  BroughtBackView,
  BudgetQuery,
  BudgetsView,
  BudgetView,
  BusinessReportQuery,
  BusinessReportView,
  BusinessView,
  ChartChoice,
  Command,
  ContactPageView,
  ContactsQuery,
  ContactsView,
  ContactView,
  CostsQuery,
  CostsView,
  CurrencyChoice,
  DayRateQuery,
  DayRateView,
  DocumentHistoryView,
  DocumentOriginalView,
  DocumentPageView,
  DocumentReviewView,
  DocumentSpaceView,
  DocumentsQuery,
  DocumentsView,
  DocumentThumbnailView,
  DocumentView,
  ErrorReport,
  ExploreQuery,
  ExploreView,
  ExportedView,
  FetchReport,
  FetchSettings,
  FetchSettingsView,
  FoundBackups,
  GoneBackView,
  HistoryView,
  HoldingsView,
  ImportFileView,
  ImportOutcome,
  InboxLineView,
  InboxQuery,
  InboxView,
  InterfaceSettings,
  InvestmentReportQuery,
  InvestmentReportView,
  InvestmentSettingsView,
  InvestmentsQuery,
  InvestmentsView,
  InvoiceFileQuery,
  InvoiceFileView,
  InvoiceFormat,
  InvoicePage,
  InvoicesQuery,
  InvoicesView,
  IssueInvoice,
  IssuePreview,
  JobPage,
  JobsQuery,
  JobsView,
  KeepingView,
  LooseOriginalsView,
  LotsQuery,
  LotsView,
  MovedBookView,
  NewBookRequest,
  OpenItemsQuery,
  OpenItemsView,
  Outcome,
  OverviewView,
  PaymentDraftQuery,
  PaymentDraftView,
  PaymentsQuery,
  PaymentsView,
  PerformanceQuery,
  PerformanceView,
  PlaceView,
  PreviewStatement,
  PriceFetchPlan,
  PriceFetchQuery,
  PriceFileInput,
  PriceHistoryQuery,
  PriceHistoryView,
  PriceListView,
  PricePreview,
  Progress,
  Query,
  RecentBookView,
  ReconcileQuery,
  ReconcileView,
  ReconciliationReportQuery,
  ReconciliationReportView,
  RegisterQuery,
  RegisterView,
  RemindersQuery,
  RemindersView,
  ReportFileQuery,
  ReportFileView,
  ReportQuery,
  ReportsView,
  ReportView,
  RulesView,
  RuleTestView,
  SavedReportView,
  ScheduleDatesQuery,
  ScheduleDatesView,
  ScheduleDay,
  SchedulesView,
  SecuritiesView,
  SecurityPageQuery,
  SecurityPageView,
  SendReminder,
  SeriesListView,
  Session,
  StatementLetterQuery,
  StatementPreview,
  StatementsView,
  SuggestionsView,
  SuggestQuery,
  SymbolFound,
  TaxCodesQuery,
  TaxCodesView,
  TaxPacksView,
  TaxRateFileInput,
  TaxRatePreview,
  TemplateKind,
  TemplateView,
  TermsListView,
  TestRule,
  TradeDraftView,
  TradePreviewQuery,
  TradePreviewView,
  TransactionHistoryView,
  TransactionView,
  UpdatesView,
  VerifyView,
} from "./bindings";

/**
 * The engine refused a request. It carries a stable code for the interface to turn into
 * words, and the particulars to put in them. `message` is English, for logs and as a
 * fallback when a code has no translation yet.
 */
export class EngineError extends Error {
  readonly code: string;
  readonly details: Readonly<Record<string, string>>;

  constructor(report: ErrorReport) {
    super(report.message);
    this.name = "EngineError";
    this.code = report.code;
    this.details = report.details;
  }
}

/** Anything thrown while reaching the engine, as an `EngineError`. */
export function toEngineError(thrown: unknown): EngineError {
  if (thrown instanceof EngineError) {
    return thrown;
  }
  if (isErrorReport(thrown)) {
    return new EngineError(thrown);
  }
  const message = thrown instanceof Error ? thrown.message : String(thrown);
  return new EngineError({ code: "engine.unreachable", message, details: {} });
}

export function isErrorReport(value: unknown): value is ErrorReport {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const report = value as Record<string, unknown>;
  return (
    typeof report.code === "string" &&
    typeof report.message === "string" &&
    typeof report.details === "object" &&
    report.details !== null
  );
}

/** How calls reach the engine. */
export interface Transport {
  /**
   * Whether the window itself grows with the text size that is kept. The desktop app's does. A
   * browser enlarges its pages by itself, with the same keys.
   */
  readonly enlargesPage: boolean;

  session(): Promise<Session>;
  currencies(): Promise<CurrencyChoice[]>;
  /** The sets of accounts a new book can begin with. */
  charts(): Promise<ChartChoice[]>;
  /** Lets the person pick a book to open. Resolves unchanged if they cancel. */
  openBook(): Promise<Session>;
  /** The books opened on this computer lately, the latest first. */
  recentBooks(): Promise<RecentBookView[]>;
  /** Opens one of those, by its key. If it does not open, the session says why. */
  openRecentBook(key: string): Promise<Session>;

  /**
   * The folder that a new book goes in, or the open one if it is to be moved, unless the person
   * chooses another. Null if it cannot go there: then they have to choose.
   */
  booksPlace(moving: boolean): Promise<PlaceView | null>;
  /**
   * Lets the person choose that folder, in a window called `title` that opens at `from`. Resolves
   * with null if they choose none, and is refused if the book cannot go there.
   */
  chooseBooksPlace(title: string, moving: boolean, from: string | null): Promise<PlaceView | null>;
  /** Makes a book in a folder of its own in `folder`, which is one of these two, and opens it. */
  createBook(request: NewBookRequest, folder: string): Promise<Session>;
  /** Lets the person choose a GnuCash file, in a window called `title`. Null if they choose none. */
  chooseImportFile(title: string): Promise<ImportFileView | null>;
  /** Makes a book from that file, in a folder of its own in `folder`, and opens it. */
  importBook(file: string, folder: string): Promise<ImportOutcome>;

  /** Whether the open book is in a good place. */
  whereabouts(): Promise<BookWhereaboutsView>;
  /** Has the open book stay where it is, although that is no good place for it. */
  keepBookHere(): Promise<void>;
  /**
   * Moves the open book to a folder of its own in `folder`, which was suggested or chosen for that.
   * It is closed for a moment at the end, so nothing is to be asked of it until this answers.
   * Resolves with null if `stopMove` ended it.
   */
  moveBook(folder: string): Promise<MovedBookView | null>;
  /** Ends the move that is under way, unless it has come to the book itself. */
  stopMove(): Promise<void>;
  /**
   * Calls `listener` as the book is moved, with how many kilobytes are done. All of them are once
   * it has come to the book itself, which is then seen through.
   */
  onMovingBook(listener: (progress: Progress) => void): () => void;

  /** Closes the open book, or puts away what is said of one that did not open. */
  closeBook(): Promise<Session>;
  /** Tries once more to open the book that did not. */
  retryBook(): Promise<Session>;

  dispatch(command: Command): Promise<Outcome>;
  query(query: Query): Promise<Answer>;

  /**
   * Calls `listener` after every change to the book, whichever window or program made
   * it. Returns a function that stops listening.
   */
  onChanged(listener: (change: BookChanged) => void): () => void;

  /**
   * Calls `listener` with the hash of each document's original as it is read in the
   * background, and with an empty one when it turns out that none can be read, or that they
   * can be after all. Returns a function that stops listening. A transport that reads nothing
   * may leave it out.
   */
  onRead?(listener: (hash: string) => void): () => void;

  /**
   * Opens a document's original in the system's own app for its kind of file. Only the
   * desktop app can; elsewhere the engine sends the file to open in the browser instead.
   */
  openOriginal?(id: string): Promise<void>;

  /**
   * Makes a report into a file and saves it where the person chooses, offering `name` and
   * `label` for the kind of file. Resolves with where it went, or null if they chose
   * nowhere. Only the desktop app can; elsewhere the browser downloads the file.
   */
  saveReportFile?(query: ReportFileQuery, name: string, label: string): Promise<string | null>;

  /**
   * Makes a business document into a file and saves it where the person chooses, offering
   * `name` and `label` for the kind of file. With `record`, the book keeps a copy as the one
   * sent once they have chosen where; without it, nothing is recorded. Resolves with where it
   * went, or null if they chose nowhere. Only the desktop app can; elsewhere the browser
   * downloads the file.
   */
  saveInvoiceFile?(
    id: string,
    format: InvoiceFormat,
    name: string,
    label: string,
    record: boolean,
  ): Promise<string | null>;

  /**
   * Makes a contact's statement of account into a letter and saves it where the person
   * chooses, offering `label` for a PDF. Nothing is recorded. Resolves with where it went, or
   * null if they chose nowhere. Only the desktop app can; elsewhere the browser downloads it.
   */
  saveStatementLetter?(query: StatementLetterQuery, label: string): Promise<string | null>;

  /**
   * Sends a customer a reminder of what is overdue: only once the person has chosen where to
   * save the letter is the reminder recorded, with the letter kept with the book. Resolves with
   * where it went, or null if they chose nowhere, when nothing is recorded. Only the desktop
   * app can; elsewhere the browser downloads the letter.
   */
  sendReminder?(request: SendReminder, label: string): Promise<string | null>;

  /**
   * Saves a template as a Typst file where the person chooses, offering `name` and `label`: with
   * `builtIn`, the one Grev comes with, to start a book's own from; without, the book's own.
   * Resolves with where it went, or null if they chose nowhere. Only the desktop app can;
   * elsewhere the browser downloads the file.
   */
  saveTemplateFile?(
    kind: TemplateKind,
    builtIn: boolean,
    name: string,
    label: string,
  ): Promise<string | null>;

  /** The folder watched for the open book's new documents, or null if none is. */
  watchedFolder?(): Promise<string | null>;

  /**
   * Lets the person choose a folder to watch for the open book's new documents. Resolves with
   * the folder watched, unchanged if they cancel. Only the desktop app can.
   */
  watchFolder?(): Promise<string | null>;

  /** Stops watching the open book's folder. */
  stopWatching?(): Promise<void>;

  /**
   * How prices are fetched from the internet for the open book on this computer, where the
   * EODHD key is kept, and what the last fetch did. Resolves with null where prices cannot be
   * fetched: the development server started without recorded responses. A transport that
   * never fetches leaves this and the five below out.
   */
  fetchSettings?(): Promise<FetchSettingsView | null>;
  /** Turns fetching on or off for the open book, and keeps its choices. */
  saveFetchSettings?(settings: FetchSettings): Promise<FetchSettingsView>;
  /** Saves the EODHD key in the system's keychain. It is never sent back. */
  savePriceKey?(key: string): Promise<FetchSettingsView>;
  /** Forgets the EODHD key. */
  forgetPriceKey?(): Promise<FetchSettingsView>;
  /** Fetches the prices and rates the open book's plan names, stored in one change. */
  fetchPrices?(): Promise<FetchReport>;
  /** Asks EODHD for the securities a name or an ISIN finds: one call. */
  searchSymbols?(words: string): Promise<SymbolFound[]>;

  /** The open book's copies, and the second place they go to. */
  backups(): Promise<BackupsView>;
  /** Makes a copy of the open book now. */
  makeBackup(): Promise<BackupsView>;
  /**
   * Takes the open book back to one of its copies, by name, or the one that did not open. The
   * book as it is now is kept first. It is closed meanwhile, so nothing is to be asked of it
   * until this answers.
   */
  goBack(name: string): Promise<GoneBackView>;
  /**
   * Lets the person choose, in a window called `title`, a folder that the copies and the
   * documents go to from now on as well. Resolves with null if they choose none. What there is
   * is then brought there by `bringToSecondPlace`.
   */
  chooseSecondPlace(title: string): Promise<BackupsView | null>;
  /** Has the copies stay in the book's own folder. What the second place holds is left there. */
  leaveSecondPlace(): Promise<BackupsView>;
  /** Brings the second place every copy and document it does not have yet: at first, a while. */
  bringToSecondPlace(): Promise<BackupsView>;
  /** Calls `listener` when the app has seen to the copies by itself. A transport whose app never
   * does may leave it out. */
  onBackupsChanged?(listener: () => void): () => void;

  /**
   * Looks for copies of books in `folder` or, given null, in one the person chooses in a window
   * called `title`. Resolves with null if they choose none.
   */
  findBackups(folder: string | null, title: string): Promise<FoundBackups | null>;
  /** Makes a book from a copy, in a folder of its own in `folder`, as for a new one, and opens it. */
  bringBackBook(request: BringBackRequest, folder: string): Promise<BroughtBackView>;
  /** Calls `listener` as a book is brought back, with how many of its documents are done. */
  onBringingBack(listener: (progress: Progress) => void): () => void;

  /** Where the open book is, and how much room it takes. Null for one held in memory. */
  bookPlace(): Promise<BookPlaceView | null>;
  /** Checks the whole of the open book, beside whatever else is done with it. */
  checkBook(): Promise<BookCheckView>;
  /** Stops the check that is under way, which is then refused with `check.stopped`. */
  stopCheck(): Promise<void>;
  /** Calls `listener` as a book is checked, with how many of its documents are done. */
  onCheckProgress(listener: (progress: Progress) => void): () => void;

  /**
   * Lets the person choose, in a window called `title`, the folder that a new one with everything in
   * the open book is to go in. Null if they choose none.
   */
  chooseExportPlace(title: string): Promise<string | null>;
  /**
   * Takes everything out of the open book, into a new folder in that one, beside whatever else is
   * done with the book. Resolves with null if `stopExport` ended it, or the book was closed.
   */
  takeOut(folder: string): Promise<ExportedView | null>;
  /** Ends the taking out that is under way. Resolves once nothing is left of it. */
  stopExport(): Promise<void>;
  /** Calls `listener` as everything is taken out, with how much of the work is done. */
  onExportProgress(listener: (progress: Progress) => void): () => void;
  /** Shows the folder that `takeOut` made in the system's own window. */
  showExport(folder: string): Promise<void>;

  /** How the interface looks on this computer. */
  interfaceSettings(): Promise<InterfaceSettings>;
  /** Keeps how large everything is to be, in per cent, and has the window grow where it can. */
  saveTextSize(textSize: number): Promise<InterfaceSettings>;

  /**
   * What is known of new versions, and whether Grev may look for them. This asks nobody. Null where
   * there are none to look for, and then nothing speaks of them.
   */
  updates(): Promise<UpdatesView | null>;
  /** Keeps whether Grev may look for new versions by itself. With a yes it does so at once. */
  allowUpdates(allowed: boolean): Promise<UpdatesView | null>;
  /** Looks for a new version now, whether or not Grev may do so by itself. */
  lookForUpdate(): Promise<UpdatesView | null>;
  /** Says no more of the version that is offered until tomorrow. */
  putOffUpdate(): Promise<UpdatesView | null>;
  /**
   * Fetches the version that is offered, checks it and installs it, which ends the app. So this
   * resolves only if `stopUpdate` ended it.
   */
  installUpdate(): Promise<void>;
  /** Ends the fetching that is under way. Resolves once it has ended. */
  stopUpdate(): Promise<void>;
  /** Calls `listener` when the app has something new to say of new versions. */
  onUpdatesChanged(listener: () => void): () => void;
  /** Calls `listener` as a new version is fetched, with how many kilobytes have come. */
  onUpdateProgress(listener: (progress: Progress) => void): () => void;

  /** The details of a fault for a report: times, versions and codes. Nothing of it is sent. */
  reportDetails(): Promise<string>;
}

/** The refusal where prices cannot be fetched from the internet. */
function cannotFetch(): Promise<never> {
  return Promise.reject(
    new EngineError({
      code: "fetch.unavailable",
      message: "Prices cannot be fetched from the internet here.",
      details: {},
    }),
  );
}

/** The engine, with a typed method for each question the interface asks. */
export class Engine {
  readonly #transport: Transport;

  constructor(transport: Transport) {
    this.#transport = transport;
  }

  get enlargesPage(): boolean {
    return this.#transport.enlargesPage;
  }

  session(): Promise<Session> {
    return this.#transport.session();
  }

  currencies(): Promise<CurrencyChoice[]> {
    return this.#transport.currencies();
  }

  charts(): Promise<ChartChoice[]> {
    return this.#transport.charts();
  }

  openBook(): Promise<Session> {
    return this.#transport.openBook();
  }

  recentBooks(): Promise<RecentBookView[]> {
    return this.#transport.recentBooks();
  }

  openRecentBook(key: string): Promise<Session> {
    return this.#transport.openRecentBook(key);
  }

  booksPlace(moving: boolean): Promise<PlaceView | null> {
    return this.#transport.booksPlace(moving);
  }

  chooseBooksPlace(title: string, moving: boolean, from: string | null): Promise<PlaceView | null> {
    return this.#transport.chooseBooksPlace(title, moving, from);
  }

  createBook(request: NewBookRequest, folder: string): Promise<Session> {
    return this.#transport.createBook(request, folder);
  }

  chooseImportFile(title: string): Promise<ImportFileView | null> {
    return this.#transport.chooseImportFile(title);
  }

  importBook(file: string, folder: string): Promise<ImportOutcome> {
    return this.#transport.importBook(file, folder);
  }

  whereabouts(): Promise<BookWhereaboutsView> {
    return this.#transport.whereabouts();
  }

  keepBookHere(): Promise<void> {
    return this.#transport.keepBookHere();
  }

  moveBook(folder: string): Promise<MovedBookView | null> {
    return this.#transport.moveBook(folder);
  }

  stopMove(): Promise<void> {
    return this.#transport.stopMove();
  }

  onMovingBook(listener: (progress: Progress) => void): () => void {
    return this.#transport.onMovingBook(listener);
  }

  closeBook(): Promise<Session> {
    return this.#transport.closeBook();
  }

  retryBook(): Promise<Session> {
    return this.#transport.retryBook();
  }

  dispatch(command: Command): Promise<Outcome> {
    return this.#transport.dispatch(command);
  }

  onChanged(listener: (change: BookChanged) => void): () => void {
    return this.#transport.onChanged(listener);
  }

  onRead(listener: (hash: string) => void): () => void {
    return this.#transport.onRead?.(listener) ?? (() => {});
  }

  /** Whether a folder can be chosen here to watch for new documents. */
  get canWatchFolder(): boolean {
    return this.#transport.watchFolder !== undefined;
  }

  async watchedFolder(): Promise<string | null> {
    return (await this.#transport.watchedFolder?.()) ?? null;
  }

  async watchFolder(): Promise<string | null> {
    return (await this.#transport.watchFolder?.()) ?? null;
  }

  async stopWatching(): Promise<void> {
    await this.#transport.stopWatching?.();
  }

  /** Fetching prices for the open book, or null where it cannot be done here. */
  async fetchSettings(): Promise<FetchSettingsView | null> {
    return (await this.#transport.fetchSettings?.()) ?? null;
  }

  saveFetchSettings(settings: FetchSettings): Promise<FetchSettingsView> {
    return this.#transport.saveFetchSettings?.(settings) ?? cannotFetch();
  }

  savePriceKey(key: string): Promise<FetchSettingsView> {
    return this.#transport.savePriceKey?.(key) ?? cannotFetch();
  }

  forgetPriceKey(): Promise<FetchSettingsView> {
    return this.#transport.forgetPriceKey?.() ?? cannotFetch();
  }

  fetchPrices(): Promise<FetchReport> {
    return this.#transport.fetchPrices?.() ?? cannotFetch();
  }

  searchSymbols(words: string): Promise<SymbolFound[]> {
    return this.#transport.searchSymbols?.(words) ?? cannotFetch();
  }

  backups(): Promise<BackupsView> {
    return this.#transport.backups();
  }

  makeBackup(): Promise<BackupsView> {
    return this.#transport.makeBackup();
  }

  goBack(name: string): Promise<GoneBackView> {
    return this.#transport.goBack(name);
  }

  chooseSecondPlace(title: string): Promise<BackupsView | null> {
    return this.#transport.chooseSecondPlace(title);
  }

  leaveSecondPlace(): Promise<BackupsView> {
    return this.#transport.leaveSecondPlace();
  }

  bringToSecondPlace(): Promise<BackupsView> {
    return this.#transport.bringToSecondPlace();
  }

  onBackupsChanged(listener: () => void): () => void {
    return this.#transport.onBackupsChanged?.(listener) ?? (() => {});
  }

  findBackups(folder: string | null, title: string): Promise<FoundBackups | null> {
    return this.#transport.findBackups(folder, title);
  }

  bringBackBook(request: BringBackRequest, folder: string): Promise<BroughtBackView> {
    return this.#transport.bringBackBook(request, folder);
  }

  onBringingBack(listener: (progress: Progress) => void): () => void {
    return this.#transport.onBringingBack(listener);
  }

  bookPlace(): Promise<BookPlaceView | null> {
    return this.#transport.bookPlace();
  }

  checkBook(): Promise<BookCheckView> {
    return this.#transport.checkBook();
  }

  stopCheck(): Promise<void> {
    return this.#transport.stopCheck();
  }

  onCheckProgress(listener: (progress: Progress) => void): () => void {
    return this.#transport.onCheckProgress(listener);
  }

  chooseExportPlace(title: string): Promise<string | null> {
    return this.#transport.chooseExportPlace(title);
  }

  takeOut(folder: string): Promise<ExportedView | null> {
    return this.#transport.takeOut(folder);
  }

  stopExport(): Promise<void> {
    return this.#transport.stopExport();
  }

  onExportProgress(listener: (progress: Progress) => void): () => void {
    return this.#transport.onExportProgress(listener);
  }

  showExport(folder: string): Promise<void> {
    return this.#transport.showExport(folder);
  }

  interfaceSettings(): Promise<InterfaceSettings> {
    return this.#transport.interfaceSettings();
  }

  saveTextSize(textSize: number): Promise<InterfaceSettings> {
    return this.#transport.saveTextSize(textSize);
  }

  updates(): Promise<UpdatesView | null> {
    return this.#transport.updates();
  }

  allowUpdates(allowed: boolean): Promise<UpdatesView | null> {
    return this.#transport.allowUpdates(allowed);
  }

  lookForUpdate(): Promise<UpdatesView | null> {
    return this.#transport.lookForUpdate();
  }

  putOffUpdate(): Promise<UpdatesView | null> {
    return this.#transport.putOffUpdate();
  }

  installUpdate(): Promise<void> {
    return this.#transport.installUpdate();
  }

  stopUpdate(): Promise<void> {
    return this.#transport.stopUpdate();
  }

  onUpdatesChanged(listener: () => void): () => void {
    return this.#transport.onUpdatesChanged(listener);
  }

  onUpdateProgress(listener: (progress: Progress) => void): () => void {
    return this.#transport.onUpdateProgress(listener);
  }

  reportDetails(): Promise<string> {
    return this.#transport.reportDetails();
  }

  /** What fetching prices would ask for, and of whom. */
  async priceFetchPlan(request: PriceFetchQuery = {}): Promise<PriceFetchPlan> {
    return answerOf(
      await this.#transport.query({ type: "priceFetchPlan", ...request }),
      "priceFetchPlan",
    );
  }

  async book(): Promise<BookView> {
    return answerOf(await this.#transport.query({ type: "book" }), "book");
  }

  async accounts(): Promise<AccountsView> {
    return answerOf(await this.#transport.query({ type: "accounts" }), "accounts");
  }

  /** What uses an account, and what keeps it from being closed or deleted. */
  async accountUses(account: string): Promise<AccountUsesView> {
    return answerOf(await this.#transport.query({ type: "accountUses", account }), "accountUses");
  }

  /** What a currency was worth on a day, in the book's own. */
  async dayRate(request: DayRateQuery): Promise<DayRateView> {
    return answerOf(await this.#transport.query({ type: "dayRate", ...request }), "dayRate");
  }

  async history(limit: number): Promise<HistoryView> {
    return answerOf(await this.#transport.query({ type: "history", limit }), "history");
  }

  async verify(): Promise<VerifyView> {
    return answerOf(await this.#transport.query({ type: "verify" }), "verify");
  }

  async register(query: RegisterQuery): Promise<RegisterView> {
    return answerOf(await this.#transport.query({ type: "register", ...query }), "register");
  }

  async transaction(id: string): Promise<TransactionView> {
    return answerOf(await this.#transport.query({ type: "transaction", id }), "transaction");
  }

  async suggest(query: SuggestQuery): Promise<SuggestionsView> {
    return answerOf(await this.#transport.query({ type: "suggest", ...query }), "suggest");
  }

  async transactionHistory(id: string): Promise<TransactionHistoryView> {
    return answerOf(
      await this.#transport.query({ type: "transactionHistory", id }),
      "transactionHistory",
    );
  }

  async previewStatement(request: PreviewStatement): Promise<StatementPreview> {
    return answerOf(
      await this.#transport.query({ type: "previewStatement", ...request }),
      "previewStatement",
    );
  }

  async statements(): Promise<StatementsView> {
    return answerOf(await this.#transport.query({ type: "statements" }), "statements");
  }

  async inbox(query: InboxQuery): Promise<InboxView> {
    return answerOf(await this.#transport.query({ type: "inbox", ...query }), "inbox");
  }

  async inboxLine(id: string): Promise<InboxLineView> {
    return answerOf(await this.#transport.query({ type: "inboxLine", id }), "inboxLine");
  }

  async rules(): Promise<RulesView> {
    return answerOf(await this.#transport.query({ type: "rules" }), "rules");
  }

  async testRule(request: TestRule): Promise<RuleTestView> {
    return answerOf(await this.#transport.query({ type: "testRule", ...request }), "testRule");
  }

  async reconcile(request: ReconcileQuery): Promise<ReconcileView> {
    return answerOf(await this.#transport.query({ type: "reconcile", ...request }), "reconcile");
  }

  async schedules(day: ScheduleDay): Promise<SchedulesView> {
    return answerOf(await this.#transport.query({ type: "schedules", ...day }), "schedules");
  }

  async scheduleDates(request: ScheduleDatesQuery): Promise<ScheduleDatesView> {
    return answerOf(
      await this.#transport.query({ type: "scheduleDates", ...request }),
      "scheduleDates",
    );
  }

  async business(): Promise<BusinessView> {
    return answerOf(await this.#transport.query({ type: "business" }), "business");
  }

  async contacts(request: ContactsQuery): Promise<ContactsView> {
    return answerOf(await this.#transport.query({ type: "contacts", ...request }), "contacts");
  }

  async contact(id: string): Promise<ContactView> {
    return answerOf(await this.#transport.query({ type: "contact", id }), "contact");
  }

  async terms(): Promise<TermsListView> {
    return answerOf(await this.#transport.query({ type: "terms" }), "terms");
  }

  async taxCodes(request: TaxCodesQuery): Promise<TaxCodesView> {
    return answerOf(await this.#transport.query({ type: "taxCodes", ...request }), "taxCodes");
  }

  async taxPacks(): Promise<TaxPacksView> {
    return answerOf(await this.#transport.query({ type: "taxPacks" }), "taxPacks");
  }

  async previewTaxRates(request: TaxRateFileInput): Promise<TaxRatePreview> {
    return answerOf(
      await this.#transport.query({ type: "previewTaxRates", ...request }),
      "previewTaxRates",
    );
  }

  async series(): Promise<SeriesListView> {
    return answerOf(await this.#transport.query({ type: "series" }), "series");
  }

  async invoices(request: InvoicesQuery): Promise<InvoicesView> {
    return answerOf(await this.#transport.query({ type: "invoices", ...request }), "invoices");
  }

  async invoice(id: string): Promise<InvoicePage> {
    return answerOf(await this.#transport.query({ type: "invoice", id }), "invoice");
  }

  async invoicePreview(request: IssueInvoice): Promise<IssuePreview> {
    return answerOf(
      await this.#transport.query({ type: "invoicePreview", ...request }),
      "invoicePreview",
    );
  }

  /** What is still open: everyone's, one side's or one contact's, now or on a day. */
  async openItems(request: OpenItemsQuery): Promise<OpenItemsView> {
    return answerOf(await this.#transport.query({ type: "openItems", ...request }), "openItems");
  }

  /** What a payment would settle, as the drawer proposes it. */
  async paymentDraft(request: PaymentDraftQuery): Promise<PaymentDraftView> {
    return answerOf(
      await this.#transport.query({ type: "paymentDraft", ...request }),
      "paymentDraft",
    );
  }

  /** What is open on one side on a day, by contact, in buckets of how long it has waited. */
  async ageing(request: AgeingQuery): Promise<AgeingView> {
    return answerOf(await this.#transport.query({ type: "ageing", ...request }), "ageing");
  }

  /** A contact with what is open with them, their documents and their payments. */
  async contactPage(id: string): Promise<ContactPageView> {
    return answerOf(await this.#transport.query({ type: "contactPage", id }), "contactPage");
  }

  /** Jobs: one contact's or everyone's, open or all, holding some words. */
  async jobs(request: JobsQuery): Promise<JobsView> {
    return answerOf(await this.#transport.query({ type: "jobs", ...request }), "jobs");
  }

  /** One job, with its documents, its costs waiting and what it earned less what it cost. */
  async job(id: string): Promise<JobPage> {
    return answerOf(await this.#transport.query({ type: "job", id }), "job");
  }

  /** Costs on bills and vouchers waiting to be charged on to a customer. */
  async costsToCharge(request: CostsQuery): Promise<CostsView> {
    return answerOf(
      await this.#transport.query({ type: "costsToCharge", ...request }),
      "costsToCharge",
    );
  }

  /** Payments received and made, each with what it settled. */
  async payments(request: PaymentsQuery): Promise<PaymentsView> {
    return answerOf(await this.#transport.query({ type: "payments", ...request }), "payments");
  }

  async securities(): Promise<SecuritiesView> {
    return answerOf(await this.#transport.query({ type: "securities" }), "securities");
  }

  async priceList(): Promise<PriceListView> {
    return answerOf(await this.#transport.query({ type: "priceList" }), "priceList");
  }

  async priceHistory(request: PriceHistoryQuery): Promise<PriceHistoryView> {
    return answerOf(
      await this.#transport.query({ type: "priceHistory", ...request }),
      "priceHistory",
    );
  }

  async previewPrices(request: PriceFileInput): Promise<PricePreview> {
    return answerOf(
      await this.#transport.query({ type: "previewPrices", ...request }),
      "previewPrices",
    );
  }

  async tradePreview(request: TradePreviewQuery): Promise<TradePreviewView> {
    return answerOf(
      await this.#transport.query({ type: "tradePreview", ...request }),
      "tradePreview",
    );
  }

  async tradeDraft(id: string): Promise<TradeDraftView> {
    return answerOf(await this.#transport.query({ type: "tradeDraft", id }), "tradeDraft");
  }

  async holdings(): Promise<HoldingsView> {
    return answerOf(await this.#transport.query({ type: "holdings" }), "holdings");
  }

  async lots(request: LotsQuery): Promise<LotsView> {
    return answerOf(await this.#transport.query({ type: "lots", ...request }), "lots");
  }

  async investments(request: InvestmentsQuery): Promise<InvestmentsView> {
    return answerOf(
      await this.#transport.query({ type: "investments", ...request }),
      "investments",
    );
  }

  async securityPage(request: SecurityPageQuery): Promise<SecurityPageView> {
    return answerOf(
      await this.#transport.query({ type: "securityPage", ...request }),
      "securityPage",
    );
  }

  async performance(request: PerformanceQuery): Promise<PerformanceView> {
    return answerOf(
      await this.#transport.query({ type: "performance", ...request }),
      "performance",
    );
  }

  /** One of the investment reports. */
  async investmentReport(request: InvestmentReportQuery): Promise<InvestmentReportView> {
    return answerOf(
      await this.#transport.query({ type: "investmentReport", ...request }),
      "investmentReport",
    );
  }

  /** One of the business reports. */
  async businessReport(request: BusinessReportQuery): Promise<BusinessReportView> {
    return answerOf(
      await this.#transport.query({ type: "businessReport", ...request }),
      "businessReport",
    );
  }

  /** Each customer with something overdue on a day, the reminder due next, and those sent. */
  async reminders(request: RemindersQuery): Promise<RemindersView> {
    return answerOf(await this.#transport.query({ type: "reminders", ...request }), "reminders");
  }

  async investmentSettings(): Promise<InvestmentSettingsView> {
    return answerOf(
      await this.#transport.query({ type: "investmentSettings" }),
      "investmentSettings",
    );
  }

  async budgets(): Promise<BudgetsView> {
    return answerOf(await this.#transport.query({ type: "budgets" }), "budgets");
  }

  async budget(request: BudgetQuery): Promise<BudgetView> {
    return answerOf(await this.#transport.query({ type: "budget", ...request }), "budget");
  }

  async reports(): Promise<ReportsView> {
    return answerOf(await this.#transport.query({ type: "reports" }), "reports");
  }

  async report(request: ReportQuery): Promise<ReportView> {
    return answerOf(await this.#transport.query({ type: "report", ...request }), "report");
  }

  /** Entries grouped and added up, as the query asks. */
  async explore(request: ExploreQuery): Promise<ExploreView> {
    return answerOf(await this.#transport.query({ type: "explore", ...request }), "explore");
  }

  /** One reconciliation of an account, set out. */
  async reconciliationReport(
    request: ReconciliationReportQuery,
  ): Promise<ReconciliationReportView> {
    return answerOf(
      await this.#transport.query({ type: "reconciliationReport", ...request }),
      "reconciliationReport",
    );
  }

  /** A report kept by name, and what it shows. */
  async savedReport(id: string): Promise<SavedReportView> {
    return answerOf(await this.#transport.query({ type: "savedReport", id }), "savedReport");
  }

  /** The book at a glance: on `today` if given, else on the computer's day. */
  async overview(today?: string): Promise<OverviewView> {
    return answerOf(
      await this.#transport.query({ type: "overview", ...(today ? { today } : {}) }),
      "overview",
    );
  }

  /** A report made into a CSV file, a workbook or a PDF. */
  async reportFile(request: ReportFileQuery): Promise<ReportFileView> {
    return answerOf(await this.#transport.query({ type: "reportFile", ...request }), "reportFile");
  }

  /**
   * Makes a report into a file and saves it: where the person chooses in the desktop app,
   * and as a download in a browser. Resolves with where it went, or null if they chose
   * nowhere.
   */
  async saveReportFile(
    request: ReportFileQuery,
    name: string,
    label: string,
  ): Promise<string | null> {
    if (this.#transport.saveReportFile) {
      return this.#transport.saveReportFile(request, name, label);
    }
    const file = await this.reportFile(request);
    return download(file.content, file.mediaType, `${name}.${request.format}`);
  }

  /** A business document made into a file, with nothing recorded. */
  async invoiceFile(request: InvoiceFileQuery): Promise<InvoiceFileView> {
    return answerOf(
      await this.#transport.query({ type: "invoiceFile", ...request }),
      "invoiceFile",
    );
  }

  /**
   * Makes a business document into a file and saves it: where the person chooses in the
   * desktop app, and as a download in a browser. With `record`, the book keeps a copy as the
   * one sent, and undo asks before taking that back. Resolves with where it went, or null if
   * they chose nowhere.
   */
  async saveInvoiceFile(
    request: InvoiceFileQuery,
    name: string,
    label: string,
    record: boolean,
  ): Promise<string | null> {
    if (this.#transport.saveInvoiceFile) {
      return this.#transport.saveInvoiceFile(request.id, request.format, name, label, record);
    }
    if (!record) {
      const file = await this.invoiceFile(request);
      return download(file.content, file.mediaType, file.fileName);
    }
    const outcome = await this.dispatch({ type: "saveInvoiceFile", ...request });
    if (outcome.result.type !== "invoiceFileSaved") {
      throw new EngineError({
        code: "engine.mismatched_answer",
        message: `The engine answered saveInvoiceFile with ${outcome.result.type}.`,
        details: {},
      });
    }
    const saved = outcome.result;
    const copy = await this.documentOriginal(saved.copy);
    return download(copy.content, saved.mediaType, saved.fileName);
  }

  /** A reminder's letter as it would be sent, with nothing recorded. */
  async reminderLetter(request: SendReminder): Promise<InvoiceFileView> {
    return answerOf(
      await this.#transport.query({ type: "reminderLetter", ...request }),
      "reminderLetter",
    );
  }

  /** A contact's statement of account as a letter, with nothing recorded. */
  async statementLetter(request: StatementLetterQuery): Promise<InvoiceFileView> {
    return answerOf(
      await this.#transport.query({ type: "statementLetter", ...request }),
      "statementLetter",
    );
  }

  /**
   * Makes a contact's statement of account into a letter and saves it: where the person
   * chooses in the desktop app, and as a download in a browser. Nothing is recorded. Resolves
   * with where it went, or null if they chose nowhere.
   */
  async saveStatementLetter(request: StatementLetterQuery, label: string): Promise<string | null> {
    if (this.#transport.saveStatementLetter) {
      return this.#transport.saveStatementLetter(request, label);
    }
    const file = await this.statementLetter(request);
    return download(file.content, file.mediaType, file.fileName);
  }

  /**
   * Sends a customer a reminder of what is overdue and saves its letter: where the person
   * chooses in the desktop app, and as a download in a browser. The reminder is recorded with
   * the letter kept with the book, and undo asks before taking that back. Resolves with where
   * it went, or null if they chose nowhere, when nothing is recorded.
   */
  async sendReminder(request: SendReminder, label: string): Promise<string | null> {
    if (this.#transport.sendReminder) {
      return this.#transport.sendReminder(request, label);
    }
    const outcome = await this.dispatch({ type: "sendReminder", ...request });
    if (outcome.result.type !== "reminderSent") {
      throw new EngineError({
        code: "engine.mismatched_answer",
        message: `The engine answered sendReminder with ${outcome.result.type}.`,
        details: {},
      });
    }
    const sent = outcome.result;
    const copy = await this.documentOriginal(sent.copy);
    return download(copy.content, sent.mediaType, sent.fileName);
  }

  /** The book's own template of a kind, if it keeps one, and the one Grev comes with. */
  async template(kind: TemplateKind): Promise<TemplateView> {
    return answerOf(await this.#transport.query({ type: "template", kind }), "template");
  }

  /**
   * Saves a template as a Typst file: where the person chooses in the desktop app, and as a
   * download in a browser. With `builtIn`, the one Grev comes with; without, the book's own.
   * Resolves with where it went, or null if they chose nowhere.
   */
  async saveTemplateFile(
    kind: TemplateKind,
    builtIn: boolean,
    name: string,
    label: string,
  ): Promise<string | null> {
    if (this.#transport.saveTemplateFile) {
      return this.#transport.saveTemplateFile(kind, builtIn, name, label);
    }
    const view = await this.template(kind);
    const content = builtIn ? view.builtIn : (view.own?.content ?? "");
    return downloadBlob(new Blob([content], { type: "text/plain" }), `${name}.typ`);
  }

  async documents(query: DocumentsQuery): Promise<DocumentsView> {
    return answerOf(await this.#transport.query({ type: "documents", ...query }), "documents");
  }

  async document(id: string): Promise<DocumentView> {
    return answerOf(await this.#transport.query({ type: "document", id }), "document");
  }

  async documentOriginal(id: string): Promise<DocumentOriginalView> {
    return answerOf(
      await this.#transport.query({ type: "documentOriginal", id }),
      "documentOriginal",
    );
  }

  async documentHistory(id: string): Promise<DocumentHistoryView> {
    return answerOf(
      await this.#transport.query({ type: "documentHistory", id }),
      "documentHistory",
    );
  }

  async documentPage(id: string, page: number): Promise<DocumentPageView> {
    return answerOf(
      await this.#transport.query({ type: "documentPage", id, page }),
      "documentPage",
    );
  }

  /** What a document says and what to do with it, read as the reader's locale writes dates. */
  async documentReview(id: string, locale: string): Promise<DocumentReviewView> {
    return answerOf(
      await this.#transport.query({ type: "documentReview", id, locale }),
      "documentReview",
    );
  }

  async keeping(): Promise<KeepingView> {
    return answerOf(await this.#transport.query({ type: "keeping" }), "keeping");
  }

  async documentSpace(): Promise<DocumentSpaceView> {
    return answerOf(await this.#transport.query({ type: "documentSpace" }), "documentSpace");
  }

  async looseOriginals(): Promise<LooseOriginalsView> {
    return answerOf(await this.#transport.query({ type: "looseOriginals" }), "looseOriginals");
  }

  async documentThumbnail(id: string): Promise<DocumentThumbnailView> {
    return answerOf(
      await this.#transport.query({ type: "documentThumbnail", id }),
      "documentThumbnail",
    );
  }

  /**
   * Opens a document's original: in the system's own app from the desktop app, and in a new
   * browser tab otherwise. A browser shows only what cannot run code there, a PDF or a
   * picture; anything else is shown as plain text.
   */
  async openOriginal(id: string): Promise<void> {
    if (this.#transport.openOriginal) {
      return this.#transport.openOriginal(id);
    }
    const original = await this.documentOriginal(id);
    const bytes = Uint8Array.from(atob(original.content), (char) => char.charCodeAt(0));
    const shown =
      original.mediaType === "application/pdf" || original.mediaType.startsWith("image/")
        ? original.mediaType
        : "text/plain";
    const url = URL.createObjectURL(new Blob([bytes], { type: shown }));
    window.open(url, "_blank", "noopener");
    setTimeout(() => URL.revokeObjectURL(url), 60_000);
  }
}

/** The engine answers each query with the matching kind of answer. This holds it to that. */
function answerOf<Kind extends Answer["type"]>(
  answer: Answer,
  kind: Kind,
): Extract<Answer, { type: Kind }> {
  if (answer.type !== kind) {
    throw new EngineError({
      code: "engine.mismatched_answer",
      message: `The engine answered a ${kind} query with ${answer.type}.`,
      details: {},
    });
  }
  return answer as Extract<Answer, { type: Kind }>;
}

/**
 * Hands a file to the browser to download, from its bytes in base64. Resolves with the name
 * it was offered under.
 */
function download(content: string, mediaType: string, fileName: string): string {
  const bytes = Uint8Array.from(atob(content), (char) => char.charCodeAt(0));
  return downloadBlob(new Blob([bytes], { type: mediaType }), fileName);
}

/** Hands a file to the browser to download. Resolves with the name it was offered under. */
function downloadBlob(blob: Blob, fileName: string): string {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = fileName;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
  return fileName;
}
