// What the app shows when no book is open: an invitation to open one, start one, or
// bring one across from GnuCash.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { describeError, useT } from "../../i18n";
import { AboutDrawer } from "./AboutDrawer";
import { NewBookDrawer } from "./NewBookDrawer";

export function WelcomeScreen() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const [creating, setCreating] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);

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

  const failure = open.error ?? importing.error;
  const busy = open.isPending || importing.isPending;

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
      <main className="main welcome pattern-blocks">
        <div className="card welcome-card">
          <div className="empty">
            <h1>{t("welcome.title")}</h1>
            <p>{t("welcome.body")}</p>
            {failure && (
              <div className="banner banner-negative" role="alert">
                <Icon name="error" />
                <span>{describeError(t, failure)}</span>
              </div>
            )}
            <div className="welcome-actions">
              <button
                type="button"
                className="btn btn-primary btn-lg"
                disabled={busy}
                onClick={() => setCreating(true)}
              >
                <Icon name="plus" />
                {t("welcome.new")}
              </button>
              <button
                type="button"
                className="btn btn-lg"
                disabled={busy}
                onClick={() => open.mutate()}
              >
                <Icon name="folder" />
                {t("welcome.open")}
              </button>
              {engine.canChooseBook && (
                <button
                  type="button"
                  className="btn btn-lg"
                  disabled={busy}
                  onClick={() => importing.mutate()}
                >
                  <Icon name="file" />
                  {t("welcome.import")}
                </button>
              )}
            </div>
            <p className="welcome-progress" role="status">
              {importing.isPending ? t("welcome.importing") : ""}
            </p>
          </div>
        </div>
      </main>
      <NewBookDrawer isOpen={creating} onClose={() => setCreating(false)} />
      <AboutDrawer isOpen={aboutOpen} onClose={() => setAboutOpen(false)} />
    </div>
  );
}
