// What the stand-in engine says of new versions, and of the details for a report. The answers are
// fixed or given by the test, and what was asked for is recorded.

import type { Progress, Transport, UpdateOffer, UpdatesView } from "../engine";
import { type Asked, announcer, type Holds, recorder } from "./standIn";

/** The calls that are answered here. */
type Calls = Pick<
  Transport,
  | "updates"
  | "allowUpdates"
  | "lookForUpdate"
  | "putOffUpdate"
  | "installUpdate"
  | "stopUpdate"
  | "onUpdatesChanged"
  | "onUpdateProgress"
  | "reportDetails"
>;

type Call = Exclude<keyof Calls, "updates" | "onUpdatesChanged" | "onUpdateProgress">;

/** A version that came out after the one that is running. */
export const NEWER: UpdateOffer = {
  version: "0.2.0",
  date: "2027-01-15",
  notes: "- Invoices can be sent by email.\n- Reports open twice as fast.",
  putOff: false,
};

export const DETAILS = "Grev 0.1.0\nWindows 10.0.26300.1\n\n2026-12-28T17:00:00Z 0.1.0 started\n";

export interface UpdateOptions {
  /** What is known at first. Left out, as for most tests, there are no versions to look for. */
  known?: Partial<UpdatesView>;
  /** The version that looking finds. */
  finds?: UpdateOffer;
  holds?: Holds<Call>;
}

export interface FakeUpdates extends Asked<Call> {
  /** The app has looked by itself, and this is what it found. */
  announceFound: (offer: UpdateOffer | null) => void;
  /** Says how much of a new version has come. */
  announceFetched: (progress: Progress) => void;
}

export function fakeUpdates(options: UpdateOptions): { calls: Calls } & FakeUpdates {
  let known: UpdatesView | null = options.known
    ? { version: "0.1.0", allowed: null, lookedAt: null, offer: null, ...options.known }
    : null;
  let stopFetching = () => {};
  const { asked, refusals, ask } = recorder(options.holds);
  const changed = announcer<[]>();
  const fetched = announcer<[Progress]>();
  const nowKnown = (what: Partial<UpdatesView>) => {
    known = known && { ...known, ...what };
    return known;
  };
  return {
    asked,
    refusals,
    announceFound: (offer) => {
      nowKnown({ offer, lookedAt: "2026-12-29T17:00:00Z" });
      changed.announce();
    },
    announceFetched: fetched.announce,
    calls: {
      updates: async () => known,
      allowUpdates: async (allowed) => {
        await ask("allowUpdates", allowed);
        return nowKnown(allowed ? { allowed } : { allowed, offer: null });
      },
      lookForUpdate: async () => {
        await ask("lookForUpdate");
        return nowKnown({ offer: options.finds ?? null, lookedAt: "2026-12-29T17:00:00Z" });
      },
      putOffUpdate: async () => {
        await ask("putOffUpdate");
        return nowKnown({ offer: known?.offer ? { ...known.offer, putOff: true } : null });
      },
      installUpdate: async () => {
        const stopped = new Promise<void>((resolve) => {
          stopFetching = resolve;
        });
        // Where nothing stops or refuses it, it ends the app, and so it never comes back.
        const done = ask("installUpdate").then(() => new Promise<void>(() => {}));
        await Promise.race([done, stopped]);
      },
      stopUpdate: async () => {
        await ask("stopUpdate");
        stopFetching();
      },
      onUpdatesChanged: changed.listen,
      onUpdateProgress: fetched.listen,
      reportDetails: async () => {
        await ask("reportDetails");
        return DETAILS;
      },
    },
  };
}
