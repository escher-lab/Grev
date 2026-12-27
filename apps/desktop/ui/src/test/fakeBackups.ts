// What the stand-in engine says of a book's copies, of the second place they go to, of a check of
// the book, and of how large everything is. The answers are fixed or given by the test, and what
// was asked for is recorded.

import type {
  BackupAttention,
  BackupsView,
  BackupView,
  BookCheckView,
  BookTrouble,
  ErrorReport,
  FoundBackups,
  MissingDocument,
  Progress,
  SecondPlaceView,
  Session,
  Transport,
} from "../engine";
import { type Asked, announcer, type Holds, recorder } from "./standIn";

/** The calls that are answered here. */
type Calls = Pick<
  Transport,
  | "enlargesPage"
  | "retryBook"
  | "backups"
  | "makeBackup"
  | "goBack"
  | "chooseSecondPlace"
  | "leaveSecondPlace"
  | "bringToSecondPlace"
  | "findBackups"
  | "bringBackBook"
  | "bookPlace"
  | "checkBook"
  | "stopCheck"
  | "interfaceSettings"
  | "saveTextSize"
> &
  Required<Pick<Transport, "onBackupsChanged" | "onBringingBack" | "onCheckProgress">>;

type Call = keyof Calls;

/** A copy of the stand-in's book. */
export function bookCopy(name: string, madeAt: string, more: Partial<BackupView> = {}): BackupView {
  return {
    name,
    madeAt,
    reason: "daily",
    kilobytes: 1024,
    readable: true,
    transactions: 3,
    lastChangeAt: madeAt,
    unchangedSince: more.asNow ?? false,
    asNow: false,
    olderVersion: false,
    ...more,
  };
}

/** The copies there are, where a test gives no others. The latest is as the book is now. */
export const COPIES: readonly BackupView[] = [
  bookCopy("latest", "2026-12-24T17:00:00Z", { asNow: true }),
  bookCopy("by-hand", "2026-12-20T17:00:00Z", { reason: "asked", transactions: 2 }),
  bookCopy("upgrade", "2026-11-30T17:00:00Z", {
    reason: "upgrade",
    transactions: 1,
    olderVersion: true,
  }),
];

/** The folder that a person chooses as the second place, and the book's own in it. */
export const SECOND_PLACE: SecondPlaceView = {
  folder: "E:\\Copies",
  bookFolder: "E:\\Copies\\Household",
  reachedAt: "2026-12-24T17:05:00Z",
  trouble: null,
  busy: false,
};

/** What is found where the copies of one book are. */
export const FOUND: FoundBackups = {
  folder: "E:\\Copies",
  books: [
    {
      folder: "E:\\Copies\\Household",
      name: "Household",
      documents: 2,
      copies: COPIES.map((copy) => ({ ...copy, asNow: false, unchangedSince: false })),
    },
  ],
};

/** A book that did not open, as its file is damaged. */
export const TROUBLE: BookTrouble = {
  folder: "D:\\Books\\Household",
  name: "Household",
  gone: false,
  error: { code: "book.damaged", message: "the file is damaged", details: {} },
  copies: [...COPIES.slice(1)],
  secondPlace: null,
};

const HEALTHY: BookCheckView = { healthy: true, transactions: 3, documents: 2, problems: [] };

export interface BackupOptions {
  /** Whether the window grows with the text size, as the desktop app's does. */
  enlargesPage?: boolean;
  copies?: readonly BackupView[];
  /** Why the last try to make a copy failed. */
  failing?: string;
  /** The second place the book has already, but for what is said here. */
  secondPlace?: Partial<SecondPlaceView>;
  /** What the Overview is to say about the copies. */
  attention?: BackupAttention;
  /** The book that should have opened and did not. */
  trouble?: BookTrouble;
  /** What a check finds. */
  check?: BookCheckView;
  /** What is in the folder that is looked in. Null where the person chooses none. */
  found?: FoundBackups | null;
  /** Whether the person closes each window that asks for a folder without choosing one. */
  choosesNone?: boolean;
  /** Of the documents that a book names again: those whose files are not there. */
  missing?: MissingDocument[];
  /** How many documents the book no longer knows once it is taken back. */
  loose?: number;
  /** Where the files of a damaged book went as it was taken back. */
  aside?: string;
  holds?: Holds<Call>;
}

export interface FakeBackups extends Asked<Call> {
  /** Says that the app has seen to the copies by itself, with the copies there are now. */
  announceCopied: (copies: readonly BackupView[]) => void;
  /** Says how far a check has got. */
  announceChecked: (progress: Progress) => void;
  /** Says how far bringing a book back has got. */
  announceBrought: (progress: Progress) => void;
}

export function fakeBackups(
  options: BackupOptions,
  app: {
    session: () => Session;
    /** Has the stand-in's book open. */
    open: () => void;
  },
): { calls: Calls; trouble: () => BookTrouble | undefined; putAway: () => void } & FakeBackups {
  let copies = [...(options.copies ?? COPIES)];
  let failing = options.failing ?? null;
  let secondPlace = options.secondPlace ? { ...SECOND_PLACE, ...options.secondPlace } : null;
  let trouble = options.trouble;
  let textSize = 100;
  let stopCheck = () => {};
  const { asked, refusals, ask } = recorder(options.holds);
  const copied = announcer();
  const checked = announcer<[Progress]>();
  const brought = announcer<[Progress]>();

  const view = (): BackupsView => ({
    folder: "C:\\Books\\Household\\backups",
    copies,
    kilobytes: copies.reduce((sum, copy) => sum + copy.kilobytes, 0),
    failing,
    secondPlace,
    attention: options.attention ?? null,
  });
  const openBook = () => {
    trouble = undefined;
    app.open();
    return app.session();
  };

  return {
    asked,
    refusals,
    trouble: () => trouble,
    putAway: () => {
      trouble = undefined;
    },
    announceCopied: (now) => {
      copies = [...now];
      copied.announce();
    },
    announceChecked: checked.announce,
    announceBrought: brought.announce,
    calls: {
      enlargesPage: options.enlargesPage ?? true,
      retryBook: async () => {
        await ask("retryBook");
        return openBook();
      },
      backups: async () => view(),
      makeBackup: async () => {
        await ask("makeBackup");
        failing = null;
        copies = [
          bookCopy("made-now", "2026-12-25T17:00:00Z", { reason: "asked", asNow: true }),
          ...copies,
        ];
        return view();
      },
      goBack: async (name) => {
        await ask("goBack", name);
        const kept = options.aside
          ? null
          : bookCopy("kept", "2026-12-25T17:00:00Z", { reason: "going_back" });
        copies = [...(kept ? [kept] : []), ...copies];
        return {
          session: openBook(),
          kept,
          aside: options.aside ?? null,
          missing: options.missing ?? [],
          loose: options.loose ?? 0,
        };
      },
      chooseSecondPlace: async (title) => {
        await ask("chooseSecondPlace", title);
        if (options.choosesNone) {
          return null;
        }
        secondPlace = { ...SECOND_PLACE, reachedAt: null };
        return view();
      },
      leaveSecondPlace: async () => {
        await ask("leaveSecondPlace");
        secondPlace = null;
        return view();
      },
      bringToSecondPlace: async () => {
        try {
          await ask("bringToSecondPlace");
        } catch (error) {
          const { reason = "other" } = (error as ErrorReport).details;
          secondPlace = secondPlace && { ...secondPlace, trouble: reason };
          throw error;
        }
        secondPlace = secondPlace && {
          ...secondPlace,
          reachedAt: "2026-12-25T17:05:00Z",
          trouble: null,
        };
        return view();
      },
      onBackupsChanged: copied.listen,
      findBackups: async (folder, title) => {
        await ask("findBackups", folder, title);
        return options.found === undefined ? FOUND : options.found;
      },
      bringBackBook: async (request, folder) => {
        await ask("bringBackBook", request, folder);
        return {
          session: openBook(),
          folder: `${folder}\\Household`,
          documents: 2,
          missing: options.missing ?? [],
        };
      },
      onBringingBack: brought.listen,
      bookPlace: async () => ({
        folder: "C:\\Books\\Household",
        kilobytes: 2048,
        documents: 2,
        documentsKilobytes: 512,
      }),
      checkBook: async () => {
        const stopped = new Promise<never>((_, refuse) => {
          stopCheck = () => refuse({ code: "check.stopped", message: "stopped", details: {} });
        });
        await Promise.race([ask("checkBook"), stopped]);
        return options.check ?? HEALTHY;
      },
      stopCheck: async () => {
        asked.push(["stopCheck"]);
        stopCheck();
      },
      onCheckProgress: checked.listen,
      interfaceSettings: async () => ({ textSize }),
      saveTextSize: async (size) => {
        await ask("saveTextSize", size);
        textSize = size;
        return { textSize };
      },
    },
  };
}
