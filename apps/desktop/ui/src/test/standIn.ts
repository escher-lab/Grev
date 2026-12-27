// What the stand-ins for the engine share: they record what was asked of them, and have a call wait,
// or refuse it, where a test says so.

import type { ErrorReport } from "../engine";

export interface Asked<Call extends string> {
  /** What was asked for, with what it was given, but for plain questions. */
  asked: [call: Call, ...given: unknown[]][];
  /** Set, they have a call refused from then on. */
  refusals: Partial<Record<Call, ErrorReport>>;
}

/** Has a call wait until its promise settles. */
export type Holds<Call extends string> = Partial<Record<Call, Promise<void>>>;

export function recorder<Call extends string>(holds: Holds<Call> = {}) {
  const asked: Asked<Call>["asked"] = [];
  const refusals: Asked<Call>["refusals"] = {};
  return {
    asked,
    refusals,
    /** Records a call, has it wait if it is to, and refuses it if it is to be refused. */
    ask: async (call: Call, ...given: unknown[]) => {
      asked.push([call, ...given]);
      await holds[call];
      const refusal = refusals[call];
      if (refusal) {
        throw refusal;
      }
    },
  };
}

/** Something that is listened for. */
export function announcer<Heard extends unknown[]>() {
  const listeners = new Set<(...heard: Heard) => void>();
  return {
    listen: (listener: (...heard: Heard) => void): (() => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    announce: (...heard: Heard) => {
      for (const listener of listeners) {
        listener(...heard);
      }
    },
  };
}
