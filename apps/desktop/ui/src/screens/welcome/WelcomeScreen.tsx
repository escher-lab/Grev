// What the app shows when no book is open: the books opened lately, and an invitation to open
// another, start one, bring one across from GnuCash, or bring one back from a copy. Where the book
// that should have opened did not, it says so first.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { useFocusKeeper } from "../../components/useFocusKeeper";
import type { BookTrouble, FoundBackups, ImportFileView, RecentBookView } from "../../engine";
import { describeError, useT } from "../../i18n";
import { BringBackDrawer } from "../backups/BringBackDrawer";
import { UpdateBanner } from "../updates/UpdateBanner";
import { AboutDrawer } from "./AboutDrawer";
import { ImportDrawer } from "./ImportDrawer";
import { NewBookDrawer } from "./NewBookDrawer";
import { Trouble } from "./Trouble";

export function WelcomeScreen({ trouble }: { trouble?: BookTrouble | undefined }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const page = useRef<HTMLElement>(null);
  useFocusKeeper(page);
  const [creating, setCreating] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [found, setFound] = useState<FoundBackups | null>(null);

  const open = useMutation({
    mutationFn: () => engine.openBook(),
    // If the reader closed the folder picker without choosing, the session comes back
    // with no book and this screen simply stays.
    onSuccess: (session) => queryClient.setQueryData(keys.session, session),
  });

  // A disk may have been connected since, so this is asked each time the screen comes up.
  const recent = useQuery({
    queryKey: keys.recentBooks,
    queryFn: () => engine.recentBooks(),
    staleTime: 0,
    gcTime: 0,
  });
  // The one that did not open is spoken of already.
  const books = (recent.data ?? []).filter((book) => book.folder !== trouble?.folder);
  const openRecent = useMutation({
    mutationFn: (key: string) => engine.openRecentBook(key),
    onSuccess: (session) => queryClient.setQueryData(keys.session, session),
  });

  const [importing, setImporting] = useState<ImportFileView | null>(null);
  const chooseFile = useMutation({
    mutationFn: () => engine.chooseImportFile(t("importBook.window")),
    onSuccess: (file) => {
      if (file !== null) {
        setImporting(file);
      }
    },
  });

  // In the folder given, or else in one that the reader chooses.
  const look = useMutation({
    mutationFn: (folder: string | null) => engine.findBackups(folder, t("bringBack.window")),
    onSuccess: (result) => {
      if (result !== null) {
        setFound(result);
      }
    },
  });

  const failure =
    open.error ??
    openRecent.error ??
    (importing === null ? chooseFile.error : null) ??
    (found === null ? look.error : null);
  const busy = open.isPending || openRecent.isPending || chooseFile.isPending || look.isPending;

  return (
    <div className="app">
      <header className="topbar">
        <strong className="topbar-name">{t("app.name")}</strong>
        <div className="topbar-actions">
          <button type="button" className="bar-button" onClick={() => setAboutOpen(true)}>
            {t("about.title")}
          </button>
        </div>
      </header>
      <UpdateBanner asks={false} />
      <main className="main welcome pattern-blocks" ref={page}>
        <div className="card welcome-card">
          {trouble && (
            <Trouble
              trouble={trouble}
              isBusy={busy}
              onBringBack={(folder) => look.mutate(folder)}
            />
          )}
          <div className="empty">
            {trouble ? (
              <h2>{t("trouble.otherwise")}</h2>
            ) : (
              <>
                <h1>{t("welcome.title")}</h1>
                <p>{t("welcome.body")}</p>
              </>
            )}
            {failure && (
              <div className="banner banner-negative" role="alert">
                <Icon name="error" />
                <span>{describeError(t, failure)}</span>
              </div>
            )}
            {books.length > 0 && (
              <RecentBooks books={books} isBusy={busy} onOpen={(key) => openRecent.mutate(key)} />
            )}
            <div className="welcome-actions">
              <button
                type="button"
                className={trouble ? "btn btn-lg" : "btn btn-primary btn-lg"}
                {...oneAtATime(busy, () => setCreating(true))}
              >
                <Icon name="plus" />
                {t("welcome.new")}
              </button>
              <button
                type="button"
                className="btn btn-lg"
                {...oneAtATime(busy, () => open.mutate())}
              >
                <Icon name="folder" />
                {t("welcome.open")}
              </button>
              <button
                type="button"
                className="btn btn-lg"
                {...oneAtATime(busy, () => chooseFile.mutate())}
              >
                <Icon name="file" />
                {t("welcome.import")}
              </button>
              <button
                type="button"
                className="btn btn-lg"
                {...oneAtATime(busy, () => look.mutate(null))}
              >
                <Icon name="restore" />
                {t("welcome.bringBack")}
              </button>
            </div>
          </div>
        </div>
      </main>
      <NewBookDrawer isOpen={creating} onClose={() => setCreating(false)} />
      <AboutDrawer isOpen={aboutOpen} onClose={() => setAboutOpen(false)} />
      <ImportDrawer
        file={importing}
        onClose={() => {
          setImporting(null);
          chooseFile.reset();
        }}
        onChooseAgain={() => chooseFile.mutate()}
        isChoosing={chooseFile.isPending}
        failure={chooseFile.error}
      />
      <BringBackDrawer
        found={found}
        onClose={() => {
          setFound(null);
          look.reset();
        }}
        onLookAgain={() => look.mutate(null)}
        isLooking={look.isPending}
        failure={look.error}
      />
    </div>
  );
}

/** The books opened lately, the latest first: one press opens one. */
function RecentBooks(props: {
  books: readonly RecentBookView[];
  isBusy: boolean;
  onOpen: (key: string) => void;
}) {
  const t = useT();
  return (
    <section className="recent-books" aria-labelledby="recent-books">
      <h2 id="recent-books">{t("welcome.recent")}</h2>
      <ul className="report-list">
        {props.books.map((book) => (
          <li key={book.key}>
            <button
              type="button"
              className="report-link"
              {...oneAtATime(props.isBusy, () => props.onOpen(book.key))}
            >
              <span className="report-link-title">{book.name}</span>
              <span className="report-link-about">
                {book.folder}
                {book.away && (
                  <span className="status">
                    <Icon name="warning" />
                    {t("welcome.recent.away")}
                  </span>
                )}
              </span>
              <Icon name="chevron" />
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
