// What the app shows when no book is open: an invitation to open one, start one, bring one across
// from GnuCash, or bring one back from a copy. Where the book that should have opened did not, it
// says so first.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { useFocusKeeper } from "../../components/useFocusKeeper";
import type { BookTrouble, FoundBackups } from "../../engine";
import { describeError, useT } from "../../i18n";
import { BringBackDrawer } from "../backups/BringBackDrawer";
import { AboutDrawer } from "./AboutDrawer";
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

  const importing = useMutation({
    mutationFn: () => engine.importBook(),
    onSuccess: (outcome) => {
      // The report waits in the cache for the book's own screens to show it.
      if (outcome.report !== null) {
        queryClient.setQueryData(keys.importReport, outcome.report);
      }
      queryClient.setQueryData(keys.session, outcome.session);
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

  const failure = open.error ?? importing.error ?? (found === null ? look.error : null);
  const busy = open.isPending || importing.isPending || look.isPending;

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
              {engine.canChooseBook && (
                <button
                  type="button"
                  className="btn btn-lg"
                  {...oneAtATime(busy, () => importing.mutate())}
                >
                  <Icon name="file" />
                  {t("welcome.import")}
                </button>
              )}
              <button
                type="button"
                className="btn btn-lg"
                {...oneAtATime(busy, () => look.mutate(null))}
              >
                <Icon name="restore" />
                {t("welcome.bringBack")}
              </button>
            </div>
            <p className="welcome-progress" role="status">
              {importing.isPending ? t("welcome.importing") : ""}
            </p>
          </div>
        </div>
      </main>
      <NewBookDrawer isOpen={creating} onClose={() => setCreating(false)} />
      <AboutDrawer isOpen={aboutOpen} onClose={() => setAboutOpen(false)} />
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
