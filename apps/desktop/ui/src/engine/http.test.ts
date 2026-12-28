// How the interface listens to the development server.

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { httpTransport } from "./http";

/** A stream of events, as a browser would hold one open. */
class Stream extends EventTarget {
  static held: Stream[] = [];
  readonly url: string;

  constructor(url: string) {
    super();
    this.url = url;
    Stream.held.push(this);
  }

  close() {
    Stream.held = Stream.held.filter((one) => one !== this);
  }
}

function tell(name: string, what: unknown) {
  for (const stream of Stream.held) {
    stream.dispatchEvent(new MessageEvent(name, { data: JSON.stringify(what) }));
  }
}

beforeEach(() => {
  Stream.held = [];
  vi.stubGlobal("EventSource", Stream);
});
afterEach(() => vi.unstubAllGlobals());

it("shares one stream among all who listen, and holds it for as long as anyone does", () => {
  const transport = httpTransport();
  const checked = vi.fn();
  const taken = vi.fn();
  const leaveChecked = transport.onCheckProgress(checked);
  const leaveTaken = transport.onExportProgress(taken);
  expect(Stream.held.map((stream) => stream.url)).toEqual(["/api/events"]);

  tell("export", { done: 1, all: 4 });
  expect(taken.mock.calls).toEqual([[{ done: 1, all: 4 }]]);
  expect(checked).not.toHaveBeenCalled();

  // One that leaves hears no more. The others do.
  leaveTaken();
  tell("export", { done: 2, all: 4 });
  tell("check", { done: 1, all: 2 });
  expect(taken).toHaveBeenCalledTimes(1);
  expect(checked.mock.calls).toEqual([[{ done: 1, all: 2 }]]);

  leaveChecked();
  expect(Stream.held).toEqual([]);
  // Whoever listens after that has a new one.
  transport.onExportProgress(taken);
  tell("export", { done: 3, all: 4 });
  expect(taken).toHaveBeenLastCalledWith({ done: 3, all: 4 });
});
