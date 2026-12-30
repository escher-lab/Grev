// The engine over HTTP, for development and tests.
//
// `grev serve <book>` has a book open on a local port, and Vite proxies `/api` to it. The requests
// are the same commands and queries the desktop app sends over its bridge.

import type { BookChanged, ErrorReport, Progress } from "./bindings";
import { EngineError, isErrorReport, type Transport, toEngineError } from "./client";

export function httpTransport(base = "/api"): Transport {
  async function call<Result>(path: string, body?: unknown): Promise<Result> {
    let response: Response;
    try {
      response = await fetch(
        `${base}${path}`,
        body === undefined
          ? undefined
          : {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify(body),
            },
      );
    } catch (thrown) {
      throw toEngineError(thrown);
    }
    if (response.ok) {
      return (await response.json()) as Result;
    }
    throw await refusal(response);
  }

  // All who listen share one stream of events. A browser holds only six connections to a server at
  // once: with a stream each, nothing would be left for a request, such as one to stop.
  let stream: EventSource | null = null;
  let listeners = 0;

  /** Listens for one of the server's events. Returns a function that stops listening. */
  function listen<Payload>(name: string, listener: (payload: Payload) => void): () => void {
    stream ??= new EventSource(`${base}/events`);
    const shared = stream;
    listeners += 1;
    const onMessage = (event: MessageEvent<string>) => {
      listener(JSON.parse(event.data) as Payload);
    };
    shared.addEventListener(name, onMessage);
    return () => {
      shared.removeEventListener(name, onMessage);
      listeners -= 1;
      if (listeners === 0) {
        shared.close();
        stream = null;
      }
    };
  }

  return {
    enlargesPage: false,
    session: () => call("/session"),
    currencies: () => call("/currencies"),
    charts: () => call("/charts"),
    // Where the desktop app would ask for a file or a folder, the development server takes the next
    // of those it was started with.
    openBook: () => call("/open", {}),
    recentBooks: () => call("/recent"),
    openRecentBook: (key) => call("/recent", { key }),
    booksPlace: (moving) => call("/new/place", { moving }),
    chooseBooksPlace: (_title, moving) => call("/new/choose", { moving }),
    createBook: (request, folder) => call("/new", { request, folder }),
    chooseImportFile: () => call("/import/file", {}),
    importBook: (file, folder) => call("/import", { file, folder }),
    whereabouts: () => call("/whereabouts"),
    keepBookHere: () => call("/whereabouts/stay", {}),
    moveBook: (folder) => call("/move", { folder }),
    stopMove: () => call("/move/stop", {}),
    closeBook: () => call("/close", {}),
    retryBook: () => call("/retry", {}),
    dispatch: (command) => call("/dispatch", command),
    query: (query) => call("/query", query),
    // The development server watches the folder it was started with, if any. Only that
    // command can change it.
    watchedFolder: async () => (await call<{ folder: string | null }>("/watch")).folder,
    // The development server fetches only from recorded responses, and offers no fetching
    // (null) when started without them.
    fetchSettings: () => call("/fetch"),
    saveFetchSettings: (settings) => call("/fetch/settings", settings),
    savePriceKey: (key) => call("/fetch/key", { key }),
    forgetPriceKey: () => call("/fetch/forget", {}),
    fetchPrices: () => call("/fetch/run", {}),
    searchSymbols: (words) => call("/fetch/search", { words }),
    // The development server makes no copies by itself, so it never says that it did.
    backups: () => call("/backups"),
    makeBackup: () => call("/backups/make", {}),
    goBack: (name) => call("/backups/go-back", { name }),
    chooseSecondPlace: () => call("/backups/place", {}),
    leaveSecondPlace: () => call("/backups/leave", {}),
    bringToSecondPlace: () => call("/backups/bring", {}),
    findBackups: (folder) => call("/backups/find", { folder }),
    bringBackBook: (request, folder) => call("/backups/bring-back", { request, folder }),
    bookPlace: () => call("/place"),
    checkBook: () => call("/check", {}),
    stopCheck: () => call("/check/stop", {}),
    chooseExportPlace: () => call("/export/choose", {}),
    takeOut: (folder) => call("/export", { folder }),
    stopExport: () => call("/export/stop", {}),
    showExport: (folder) => call("/export/show", { folder }),
    interfaceSettings: () => call("/interface"),
    saveTextSize: (textSize) => call("/interface", { textSize }),
    // The development server offers what a file tells of, and installs nothing. Started without one
    // it answers null, and nothing speaks of new versions.
    updates: () => call("/updates"),
    allowUpdates: (allowed) => call("/updates/allow", { allowed }),
    lookForUpdate: () => call("/updates/look", {}),
    putOffUpdate: () => call("/updates/put-off", {}),
    installUpdate: () => call("/updates/install", {}),
    stopUpdate: () => call("/updates/stop", {}),
    reportDetails: () => call("/report"),

    onChanged: (listener) => listen<BookChanged>("changed", listener),
    onRead: (listener) => listen<{ hash: string }>("read", ({ hash }) => listener(hash)),
    onBringingBack: (listener) => listen<Progress>("bringing", listener),
    onCheckProgress: (listener) => listen<Progress>("check", listener),
    onMovingBook: (listener) => listen<Progress>("moving", listener),
    onExportProgress: (listener) => listen<Progress>("export", listener),
    onUpdatesChanged: (listener) => listen<null>("updates", () => listener()),
    onUpdateProgress: (listener) => listen<Progress>("update", listener),
  };
}

/** Reads the engine's refusal out of a failed response. */
async function refusal(response: Response): Promise<EngineError> {
  let report: unknown;
  try {
    report = await response.json();
  } catch {
    report = undefined;
  }
  if (isErrorReport(report)) {
    return new EngineError(report);
  }
  const fallback: ErrorReport = {
    code: "engine.unreachable",
    message: `The engine answered with status ${response.status}.`,
    details: { status: String(response.status) },
  };
  return new EngineError(fallback);
}
