// A book, served to a page: the engine as `grev serve` runs it, and the built interface before it.

import { type ChildProcess, spawn } from "node:child_process";
import { cpSync, mkdirSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { join } from "node:path";
import { preview } from "vite";
import type { Answer, Command, Outcome, Query } from "../../src/engine/bindings";
import { books, built, desks, environment, program, project, ui } from "./places";

/** What a server is started with, besides a book. */
export interface Start {
  /** What a person would choose in Windows' own windows, in turn. */
  pick?: string[];
  /** A file that tells of a new version of Grev, as a release does. */
  update?: string;
  /** Read no document, as where the reader cannot be locked in. */
  readingOff?: boolean;
}

/** The engine, with a book open. */
export interface Engine {
  /** Where it listens. */
  address: string;
  send(command: Command): Promise<Outcome>;
  ask<Kind extends Query["type"]>(
    query: Extract<Query, { type: Kind }>,
  ): Promise<Extract<Answer, { type: Kind }>>;
  /** Asks for something that is neither a command nor a query: `backups/make`, say. */
  tell(path: string, body: unknown): Promise<unknown>;
  stop(): Promise<void>;
}

/** An engine with the interface before it, for a page to open. */
export interface Served extends Engine {
  url: string;
  /** The folder that holds the book and its server's settings. */
  desk: string;
  /** The book's own folder. */
  book: string;
}

/** Starts the engine on the book in the folder `book`, with its settings in `desk`. */
export async function start(desk: string, book: string, given: Start = {}): Promise<Engine> {
  const port = await freePort();
  const engine = spawn(
    program(),
    [
      ...["serve", book, "--port", String(port)],
      ...["--fetch-fixtures", join(project, "crates/grev-fetch/tests/responses")],
      ...(given.pick ?? []).flatMap((path) => ["--pick", path]),
      ...(given.update ? ["--update", given.update] : []),
      ...(given.readingOff ? ["--reading-off"] : []),
    ],
    { env: environment(desk), stdio: ["ignore", "pipe", "pipe"], windowsHide: true },
  );
  await listening(engine);

  const address = `http://127.0.0.1:${port}`;
  const tell = async (path: string, body: unknown): Promise<unknown> => {
    const response = await fetch(`${address}/api/${path}`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    const said = await response.text();
    if (!response.ok) {
      throw new Error(`${path} ${JSON.stringify(body).slice(0, 400)}: ${response.status} ${said}`);
    }
    return JSON.parse(said);
  };
  return {
    address,
    send: (command) => tell("dispatch", command) as Promise<Outcome>,
    ask: (query) => tell("query", query) as never,
    tell,
    stop: () => ended(engine),
  };
}

let served = 0;

/** Serves a copy of the book called `name` to a page. */
export async function serve(name: string, given: Start = {}): Promise<Served> {
  served += 1;
  const desk = join(desks, `${process.pid}-${served}-${name}`);
  const book = join(desk, name);
  mkdirSync(desk, { recursive: true });
  cpSync(join(books, name), book, { recursive: true });
  const engine = await start(desk, book, given);
  const front = await preview({
    configFile: false,
    root: ui,
    logLevel: "error",
    build: { outDir: built },
    // A file that is missing is missed, and not answered with the app's own page.
    appType: "mpa",
    preview: {
      host: "127.0.0.1",
      port: 0,
      proxy: { "/api": { target: engine.address, changeOrigin: true } },
    },
  });
  const url = front.resolvedUrls?.local[0];
  if (!url) {
    throw new Error("The interface is not served anywhere.");
  }
  return {
    ...engine,
    url,
    desk,
    book,
    stop: async () => {
      await front.close();
      await engine.stop();
      rmSync(desk, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
    },
  };
}

function freePort(): Promise<number> {
  return new Promise((done, failed) => {
    const probe = createServer();
    probe.once("error", failed);
    probe.listen(0, "127.0.0.1", () => {
      const address = probe.address();
      probe.close(() => done(typeof address === "object" && address ? address.port : 0));
    });
  });
}

/** Waits until the engine answers. */
function listening(engine: ChildProcess): Promise<void> {
  return new Promise((done, failed) => {
    let said = "";
    const hear = (words: Buffer) => {
      said += words.toString();
      if (said.includes("Serving the book on")) {
        done();
      }
    };
    engine.stdout?.on("data", hear);
    engine.stderr?.on("data", hear);
    engine.once("error", failed);
    engine.once("exit", (code) => failed(new Error(`grev serve ended with ${code}: ${said}`)));
  });
}

function ended(engine: ChildProcess): Promise<void> {
  return new Promise((done) => {
    if (engine.exitCode !== null || engine.signalCode !== null) {
      done();
      return;
    }
    engine.removeAllListeners("exit");
    engine.once("exit", () => done());
    engine.kill();
  });
}
