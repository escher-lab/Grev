// What the stand-in engine says of where books are and are to go, and of the books opened lately. The
// answers are fixed or given by the test, and what was asked for is recorded.

import type {
  BookWhereaboutsView,
  ImportFileView,
  ImportReport,
  MovedBookView,
  PlaceView,
  Progress,
  RecentBookView,
  Session,
  Transport,
} from "../engine";
import { type Asked, announcer, type Holds, recorder } from "./standIn";

/** The calls that are answered here. */
type Calls = Pick<
  Transport,
  | "recentBooks"
  | "openRecentBook"
  | "booksPlace"
  | "chooseBooksPlace"
  | "createBook"
  | "chooseImportFile"
  | "importBook"
  | "whereabouts"
  | "keepBookHere"
  | "moveBook"
  | "stopMove"
  | "onMovingBook"
>;

type Call = keyof Calls;

/** The folder that is suggested for books. */
export const SUGGESTED: PlaceView = {
  folder: "C:\\Users\\Sam\\Grev",
  kind: "fine",
  service: null,
};

/** Another folder that the person chooses. */
export const ANOTHER: PlaceView = { folder: "D:\\Accounts", kind: "fine", service: null };

/** One that a service keeps in the cloud. */
export const SYNCED: PlaceView = {
  folder: "C:\\Users\\Sam\\Dropbox",
  kind: "synced",
  service: "Dropbox",
};

/** The file the person chooses to import. */
export const GNUCASH_FILE: ImportFileView = {
  path: "C:\\Users\\Sam\\Documents\\Household.gnucash",
  name: "Household.gnucash",
};

/** Books opened lately, one of them on a disk that is not there. */
export const RECENT: readonly RecentBookView[] = [
  { key: "one", name: "Household", folder: "C:\\Users\\Sam\\Grev\\Household", away: false },
  { key: "two", name: "Workshop", folder: "E:\\Books\\Workshop", away: true },
];

export interface PlaceOptions {
  /** The folder suggested for a book. Null where none can be kept there. */
  suggested?: PlaceView | null;
  /** The folder the person chooses. Null where they close the window without choosing one. */
  chosen?: PlaceView | null;
  /** The file the person chooses to import, or null in the same way. */
  file?: ImportFileView | null;
  recent?: readonly RecentBookView[];
  /** Where the open book is. */
  whereabouts?: PlaceView;
  /** What else is said of a book that was moved. */
  moved?: Partial<MovedBookView>;
  holds?: Holds<Call>;
}

export interface FakePlaces extends Asked<Call> {
  /** Says how far moving the book has got. */
  announceMoved: (progress: Progress) => void;
}

export function fakePlaces(
  options: PlaceOptions,
  app: {
    session: () => Session;
    /** Has the stand-in's book open, by this name if one is given. */
    open: (name?: string) => void;
    /** What an import says of itself. */
    imported: ImportReport;
  },
): { calls: Calls } & FakePlaces {
  let whereabouts: BookWhereaboutsView = {
    place: options.whereabouts ?? {
      folder: `${SUGGESTED.folder}\\Household`,
      kind: "fine",
      service: null,
    },
    stays: false,
  };
  let stopMove = () => {};
  const { asked, refusals, ask } = recorder(options.holds);
  const moved = announcer<[Progress]>();
  const openBook = (name?: string) => {
    app.open(name);
    return app.session();
  };

  return {
    asked,
    refusals,
    announceMoved: moved.announce,
    calls: {
      recentBooks: async () => [...(options.recent ?? [])],
      openRecentBook: async (key) => {
        await ask("openRecentBook", key);
        return openBook(options.recent?.find((book) => book.key === key)?.name);
      },
      booksPlace: async () => (options.suggested === undefined ? SUGGESTED : options.suggested),
      chooseBooksPlace: async (title, moving, from) => {
        await ask("chooseBooksPlace", title, moving, from);
        return options.chosen === undefined ? ANOTHER : options.chosen;
      },
      createBook: async (request, folder) => {
        await ask("createBook", request, folder);
        return openBook(request.name);
      },
      chooseImportFile: async (title) => {
        await ask("chooseImportFile", title);
        return options.file === undefined ? GNUCASH_FILE : options.file;
      },
      importBook: async (file, folder) => {
        await ask("importBook", file, folder);
        return { session: openBook(), report: app.imported };
      },
      whereabouts: async () => whereabouts,
      keepBookHere: async () => {
        await ask("keepBookHere");
        whereabouts = { ...whereabouts, stays: true };
      },
      moveBook: async (folder) => {
        const stopped = new Promise<boolean>((resolve) => {
          stopMove = () => resolve(false);
        });
        const isMoved = await Promise.race([ask("moveBook", folder).then(() => true), stopped]);
        if (!isMoved) {
          return null;
        }
        const old = whereabouts.place.folder;
        const now = `${folder}\\Household`;
        whereabouts = { place: { folder: now, kind: "fine", service: null }, stays: false };
        return {
          session: app.session(),
          folder: now,
          documents: 2,
          missing: 0,
          damaged: 0,
          old: { kind: "renamed", path: `${old} (moved to ${folder})` },
          ...options.moved,
        };
      },
      stopMove: async () => {
        await ask("stopMove");
        stopMove();
      },
      onMovingBook: moved.listen,
    },
  };
}
