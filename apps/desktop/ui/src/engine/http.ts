// The engine over HTTP, for development and tests.
//
// `grev serve <book>` exposes one book on a local port, and Vite proxies `/api` to it.
// The requests are the same commands and queries the desktop app sends over its bridge.

import type { BookChanged, ErrorReport } from "./bindings";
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
    session: () => call("/session"),
    currencies: () => call("/currencies"),
    charts: () => call("/charts"),
    openBook: unsupported,
    createBook: unsupported,
    importBook: unsupported,
    closeBook: unsupported,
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

    onChanged(listener) {
      const source = new EventSource(`${base}/events`);
      const onMessage = (event: MessageEvent<string>) => {
        listener(JSON.parse(event.data) as BookChanged);
      };
      source.addEventListener("changed", onMessage);
      return () => {
        source.removeEventListener("changed", onMessage);
        source.close();
      };
    },

    onRead(listener) {
      const source = new EventSource(`${base}/events`);
      const onMessage = (event: MessageEvent<string>) => {
        listener((JSON.parse(event.data) as { hash: string }).hash);
      };
      source.addEventListener("read", onMessage);
      return () => {
        source.removeEventListener("read", onMessage);
        source.close();
      };
    },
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
