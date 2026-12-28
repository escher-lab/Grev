// What the stand-in engine says of taking everything out of a book. The answers are fixed or given by
// the test, and what was asked for is recorded.

import type { ExportedView, Progress, Transport } from "../engine";
import { type Asked, announcer, type Holds, recorder } from "./standIn";

/** The calls that are answered here. */
type Calls = Pick<
  Transport,
  "chooseExportPlace" | "takeOut" | "stopExport" | "onExportProgress" | "showExport"
>;

type Call = keyof Calls;

/** The folder that a person chooses for it. */
export const EXPORT_PLACE = "D:\\Accounts";

export interface ExportOptions {
  /** Whether the person closes the window that asks for a folder without choosing one. */
  choosesNone?: boolean;
  /** What else is said of what was taken out. */
  taken?: Partial<ExportedView>;
  holds?: Holds<Call>;
}

export interface FakeExport extends Asked<Call> {
  /** Says how far taking everything out has got. */
  announceTaken: (progress: Progress) => void;
}

export function fakeExport(options: ExportOptions): { calls: Calls } & FakeExport {
  let stopExport = () => {};
  const { asked, refusals, ask } = recorder(options.holds);
  const taken = announcer<[Progress]>();
  return {
    asked,
    refusals,
    announceTaken: taken.announce,
    calls: {
      chooseExportPlace: async (title) => {
        await ask("chooseExportPlace", title);
        return options.choosesNone ? null : EXPORT_PLACE;
      },
      takeOut: async (folder) => {
        const stopped = new Promise<boolean>((resolve) => {
          stopExport = () => resolve(false);
        });
        const isDone = await Promise.race([ask("takeOut", folder).then(() => true), stopped]);
        return isDone
          ? {
              folder: `${folder}\\Household export 2026-12-27`,
              at: "2026-12-27T17:00:00Z",
              transactions: 1234,
              documents: 2,
              missing: 0,
              damaged: 0,
              ...options.taken,
            }
          : null;
      },
      stopExport: async () => {
        await ask("stopExport");
        stopExport();
      },
      onExportProgress: taken.listen,
      showExport: (folder) => ask("showExport", folder),
    },
  };
}
