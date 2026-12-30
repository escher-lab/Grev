// The engine inside the desktop app: calls go straight to the Rust code in the same
// process, with no server and no port.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BookChanged, Progress } from "./bindings";
import { type Transport, toEngineError } from "./client";

/** The event the shell sends to every window after a command alters the book. */
const BOOK_CHANGED = "book-changed";

/** The event the shell sends to every window as each document is read, with its hash. */
const DOCUMENTS_READ = "documents-read";

/** The event the shell sends to every window when it has seen to the book's copies by itself. */
const BACKUPS_CHANGED = "backups-changed";

/** The events the shell sends to every window as a book is brought back, and as one is checked:
 * how many of its documents are done. */
const BRINGING_BACK = "bringing-back";
const CHECK_PROGRESS = "check-progress";

/** The event the shell sends to every window as the book is moved: how many kilobytes are done. */
const MOVING_BOOK = "moving-book";

/** The event the shell sends to every window as everything is taken out of the book: how much of the
 * work is done. */
const TAKING_OUT = "taking-out";

/** The event the shell sends to every window when it has something new to say of new versions, and
 * as one is fetched: how many kilobytes have come. */
const UPDATES_CHANGED = "updates-changed";
const UPDATE_PROGRESS = "update-progress";

export function tauriTransport(): Transport {
  async function call<Result>(command: string, args?: Record<string, unknown>): Promise<Result> {
    try {
      return await invoke<Result>(command, args);
    } catch (thrown) {
      // The shell rejects with the engine's own report: a code and its particulars.
      throw toEngineError(thrown);
    }
  }

  return {
    enlargesPage: true,
    session: () => call("session"),
    currencies: () => call("currencies"),
    charts: () => call("charts"),
    openBook: () => call("open_book"),
    recentBooks: () => call("recent_books"),
    openRecentBook: (key) => call("open_recent_book", { key }),
    booksPlace: (moving) => call("books_place", { moving }),
    chooseBooksPlace: (title, moving, from) => call("choose_books_place", { title, moving, from }),
    createBook: (request, folder) => call("create_book", { request, folder }),
    chooseImportFile: (title) => call("choose_import_file", { title }),
    importBook: (file, folder) => call("import_book", { file, folder }),
    whereabouts: () => call("book_whereabouts"),
    keepBookHere: () => call("keep_book_here"),
    moveBook: (folder) => call("move_book", { folder }),
    stopMove: () => call("stop_move"),
    closeBook: () => call("close_book"),
    retryBook: () => call("retry_book"),
    dispatch: (command) => call("dispatch", { command }),
    query: (query) => call("query", { query }),
    openOriginal: (id) => call("open_original", { id }),
    saveReportFile: (query, name, label) => call("save_report_file", { query, name, label }),
    saveInvoiceFile: (id, format, name, label, record) =>
      call("save_invoice_file", { id, format, name, label, record }),
    saveStatementLetter: (query, label) => call("save_statement_letter", { query, label }),
    sendReminder: (request, label) => call("send_reminder", { request, label }),
    saveTemplateFile: (kind, builtIn, name, label) =>
      call("save_template_file", { kind, builtIn, name, label }),
    watchedFolder: () => call("watched_folder"),
    watchFolder: () => call("watch_folder"),
    stopWatching: () => call("stop_watching"),
    fetchSettings: () => call("fetch_settings"),
    saveFetchSettings: (settings) => call("save_fetch_settings", { settings }),
    savePriceKey: (key) => call("save_price_key", { key }),
    forgetPriceKey: () => call("forget_price_key"),
    fetchPrices: () => call("fetch_prices"),
    searchSymbols: (words) => call("search_symbols", { words }),
    backups: () => call("backups"),
    makeBackup: () => call("make_backup"),
    goBack: (name) => call("go_back", { name }),
    chooseSecondPlace: (title) => call("choose_second_place", { title }),
    leaveSecondPlace: () => call("leave_second_place"),
    bringToSecondPlace: () => call("bring_to_second_place"),
    findBackups: (folder, title) => call("find_backups", { folder, title }),
    bringBackBook: (request, folder) => call("bring_back_book", { request, folder }),
    bookPlace: () => call("book_place"),
    checkBook: () => call("check_book"),
    stopCheck: () => call("stop_check"),
    chooseExportPlace: (title) => call("choose_export_place", { title }),
    takeOut: (folder) => call("take_out", { folder }),
    stopExport: () => call("stop_export"),
    showExport: (folder) => call("show_export", { folder }),
    interfaceSettings: () => call("interface_settings"),
    saveTextSize: (textSize) => call("save_text_size", { textSize }),
    updates: () => call("updates"),
    allowUpdates: (allowed) => call("allow_updates", { allowed }),
    lookForUpdate: () => call("look_for_update"),
    putOffUpdate: () => call("put_off_update"),
    installUpdate: () => call("install_update"),
    stopUpdate: () => call("stop_update"),
    reportDetails: () => call("report_details"),

    onChanged(listener) {
      return subscribe<BookChanged>(BOOK_CHANGED, listener);
    },

    onRead(listener) {
      return subscribe<string>(DOCUMENTS_READ, listener);
    },

    onBackupsChanged(listener) {
      return subscribe<null>(BACKUPS_CHANGED, () => listener());
    },

    onBringingBack(listener) {
      return subscribe<Progress>(BRINGING_BACK, listener);
    },

    onCheckProgress(listener) {
      return subscribe<Progress>(CHECK_PROGRESS, listener);
    },

    onMovingBook(listener) {
      return subscribe<Progress>(MOVING_BOOK, listener);
    },

    onExportProgress(listener) {
      return subscribe<Progress>(TAKING_OUT, listener);
    },

    onUpdatesChanged(listener) {
      return subscribe<null>(UPDATES_CHANGED, () => listener());
    },

    onUpdateProgress(listener) {
      return subscribe<Progress>(UPDATE_PROGRESS, listener);
    },
  };
}

/** Listens for one of the shell's events. Returns a function that stops listening. */
function subscribe<Payload>(name: string, listener: (payload: Payload) => void): () => void {
  // Subscribing is asynchronous. If the caller stops before it completes, stop as soon as
  // it does.
  let stopped = false;
  let stop: (() => void) | undefined;
  void listen<Payload>(name, (event) => listener(event.payload)).then((unlisten) => {
    if (stopped) {
      unlisten();
    } else {
      stop = unlisten;
    }
  });
  return () => {
    stopped = true;
    stop?.();
  };
}
