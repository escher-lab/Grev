// The engine over HTTP, for development and tests.
//
// `grev serve <book>` exposes one book on a local port, and Vite proxies `/api` to it.
// The requests are the same commands and queries the desktop app sends over its bridge.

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

  /** Listens for one of the server's events. Returns a function that stops listening. */
  function listen<Payload>(name: string, listener: (payload: Payload) => void): () => void {
    const source = new EventSource(`${base}/events`);
    const onMessage = (event: MessageEvent<string>) => {
      listener(JSON.parse(event.data) as Payload);
    };
    source.addEventListener(name, onMessage);
    return () => {
      source.removeEventListener(name, onMessage);
      source.close();
    };
  }

  const unsupported = (): Promise<never> =>
    Promise.reject(
      new EngineError({
        code: "engine.unsupported",
        message: "The development server serves one book and cannot open or create another.",
        details: {},
      }),
    );

  return {
    canChooseBook: false,
    enlargesPage: false,
    session: () => call("/session"),
    currencies: () => call("/currencies"),
    charts: () => call("/charts"),
    openBook: unsupported,
    createBook: unsupported,
    importBook: unsupported,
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
    // Where the desktop app would ask for a folder, the development server takes the next of
    // those it was started with. It makes no copies by itself, so it never says that it did.
    backups: () => call("/backups"),
    makeBackup: () => call("/backups/make", {}),
    goBack: (name) => call("/backups/go-back", { name }),
    chooseSecondPlace: () => call("/backups/place", {}),
    leaveSecondPlace: () => call("/backups/leave", {}),
    bringToSecondPlace: () => call("/backups/bring", {}),
    findBackups: (folder) => call("/backups/find", { folder }),
    bringBackBook: (request) => call("/backups/bring-back", request),
    bookPlace: () => call("/place"),
    checkBook: () => call("/check", {}),
    stopCheck: () => call("/check/stop", {}),
    interfaceSettings: () => call("/interface"),
    saveTextSize: (textSize) => call("/interface", { textSize }),

    onChanged: (listener) => listen<BookChanged>("changed", listener),
    onRead: (listener) => listen<{ hash: string }>("read", ({ hash }) => listener(hash)),
    onBringingBack: (listener) => listen<Progress>("bringing", listener),
    onCheckProgress: (listener) => listen<Progress>("check", listener),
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
