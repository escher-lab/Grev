// The engine inside the desktop app: calls go straight to the Rust code in the same
// process, with no server and no port.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BookChanged } from "./bindings";
import { type Transport, toEngineError } from "./client";

/** The event the shell sends to every window after a command alters the book. */
const BOOK_CHANGED = "book-changed";

/** The event the shell sends to every window as each document is read, with its hash. */
const DOCUMENTS_READ = "documents-read";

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
    canChooseBook: true,
    session: () => call("session"),
    currencies: () => call("currencies"),
    charts: () => call("charts"),
    openBook: () => call("open_book"),
    createBook: (request) => call("create_book", { request }),
    importBook: () => call("import_book"),
    closeBook: () => call("close_book"),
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

    onChanged(listener) {
      return subscribe<BookChanged>(BOOK_CHANGED, listener);
    },

    onRead(listener) {
      return subscribe<string>(DOCUMENTS_READ, listener);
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
