// The settings: the book's copies and where else they go, the book itself and a check of it, taking
// everything out of it, how large everything on the screen is, new versions of Grev, what to do when
// something goes wrong, and the way to the settings that are kept with what they are about.

import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useId, useRef, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { TEXT_SIZES, useTextSize } from "../../app/textSize";
import { Icon } from "../../components/Icon";
import { useFocusKeeper } from "../../components/useFocusKeeper";
import { readerLocale } from "../../format/amount";
import { describeError, useT } from "../../i18n";
import { GoBackDrawer } from "../backups/GoBackDrawer";
import { fileSize } from "../documents/words";
import { useAnnouncement } from "../inbox/InboxFrame";
import { FetchDrawer } from "../investments/FetchDrawer";
import { SettingsDrawer } from "../investments/SettingsDrawer";
import { MoveDrawer } from "../places/MoveDrawer";
import { whereaboutsLine } from "../places/words";
import { NewVersions } from "../updates/NewVersions";
import { BackupsSections } from "./BackupsSections";
import { CheckBook } from "./CheckBook";
import { SomethingWrong } from "./SomethingWrong";
import { TakeOut } from "./TakeOut";

export function AppSettingsScreen() {
  const engine = useEngine();
  const t = useT();
  const page = useRef<HTMLDivElement>(null);
  useFocusKeeper(page);
  const backups = useQuery({ queryKey: keys.backups, queryFn: () => engine.backups() });
  const [goingBack, setGoingBack] = useState(false);
  return (
    <main className="main">
      <div className="page settings-page" ref={page}>
        <ProblemBanner />
        <div className="page-head">
          <div>
            <h1>{t("appSettings.title")}</h1>
            <p>{t("appSettings.subtitle")}</p>
          </div>
        </div>
        <BackupsSections onGoBack={() => setGoingBack(true)} />
        <ThisBook onGoBack={() => setGoingBack(true)} />
        <TakeOut />
        <TextSize />
        <NewVersions heading="h2" className="keeping-section" />
        <SomethingWrong />
        <Elsewhere />
      </div>
      <GoBackDrawer
        isOpen={goingBack}
        onClose={() => setGoingBack(false)}
        copies={backups.data?.copies ?? []}
      />
    </main>
  );
}

/** Where the book is and how large, moving it elsewhere, and a check of it. */
function ThisBook(props: { onGoBack: () => void }) {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const place = useQuery({ queryKey: keys.bookPlace, queryFn: () => engine.bookPlace() });
  const whereabouts = useQuery({
    queryKey: keys.whereabouts,
    queryFn: () => engine.whereabouts(),
  });
  const line = whereabouts.data && whereaboutsLine(t, whereabouts.data.place);
  const [moving, setMoving] = useState(false);
  return (
    <section className="keeping-section" aria-labelledby="this-book">
      <h2 id="this-book">{t("thisBook.title")}</h2>
      {place.isError && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, place.error)}</span>
        </div>
      )}
      {place.data && (
        <dl className="settings-facts">
          <dt>{t("thisBook.folder")}</dt>
          <dd>{place.data.folder}</dd>
          <dt>{t("thisBook.size")}</dt>
          <dd>{fileSize(t, place.data.kilobytes * 1024, locale)}</dd>
          <dt>{t("thisBook.documents")}</dt>
          <dd>
            {t("thisBook.documents.value", {
              count: place.data.documents,
              size: fileSize(t, place.data.documentsKilobytes * 1024, locale),
            })}
          </dd>
        </dl>
      )}
      {line && (
        <p className="status status-warning">
          <Icon name="warning" />
          <span>{line}</span>
        </p>
      )}
      <div className="keeping-actions">
        <button type="button" className="btn" onClick={() => setMoving(true)}>
          <Icon name="folder" />
          {t("thisBook.move")}
        </button>
      </div>
      <MoveDrawer isOpen={moving} onClose={() => setMoving(false)} />
      <CheckBook onGoBack={props.onGoBack} />
    </section>
  );
}

/** How large everything on the screen is, in a few steps. */
function TextSize() {
  const engine = useEngine();
  const t = useT();
  const hint = useId();
  const { size, choose } = useTextSize();
  return (
    <section className="keeping-section" aria-labelledby="text-size">
      <h2 id="text-size">{t("textSize.title")}</h2>
      <p className="muted keeping-hint" id={hint}>
        {t(engine.enlargesPage ? "textSize.hint" : "textSize.hint.browser")}
      </p>
      <div className="keeping-actions">
        <fieldset className="segmented" aria-describedby={hint}>
          <legend className="sr-only">{t("textSize.title")}</legend>
          {TEXT_SIZES.map((one) => (
            <button key={one} type="button" aria-pressed={one === size} onClick={() => choose(one)}>
              {t("percent", { figure: one })}
            </button>
          ))}
        </fieldset>
      </div>
    </section>
  );
}

/** The settings that are kept with what they are about: the way there, or the drawer itself. */
function Elsewhere() {
  const engine = useEngine();
  const t = useT();
  const [announcement, announce] = useAnnouncement();
  const [open, setOpen] = useState<"prices" | "investments" | null>(null);
  // Null where prices cannot be fetched here, and then nothing offers to.
  const fetchable = useQuery({
    queryKey: keys.fetchSettings,
    queryFn: () => engine.fetchSettings(),
  });
  return (
    <section className="keeping-section" aria-labelledby="elsewhere">
      <h2 id="elsewhere">{t("elsewhere.title")}</h2>
      <ul className="report-list">
        <li>
          <Link to="/documents/keeping" className="report-link">
            <Row name={t("keeping.watch.title")} about={t("elsewhere.watch")} />
          </Link>
        </li>
        {fetchable.data && (
          <li>
            <button type="button" className="report-link" onClick={() => setOpen("prices")}>
              <Row name={t("fetch.title")} about={t("elsewhere.prices")} />
            </button>
          </li>
        )}
        <li>
          <button type="button" className="report-link" onClick={() => setOpen("investments")}>
            <Row name={t("settings.title")} about={t("elsewhere.investments")} />
          </button>
        </li>
        <li>
          <Link to="/business/settings" className="report-link">
            <Row name={t("elsewhere.business.title")} about={t("elsewhere.business")} />
          </Link>
        </li>
      </ul>
      <p className="keeping-note" role="status">
        {announcement}
      </p>
      <FetchDrawer isOpen={open === "prices"} onClose={() => setOpen(null)} onDone={announce} />
      <SettingsDrawer
        isOpen={open === "investments"}
        onClose={() => setOpen(null)}
        onDone={announce}
      />
    </section>
  );
}

function Row(props: { name: ReactNode; about: ReactNode }) {
  return (
    <>
      <span className="report-link-title">{props.name}</span>
      <span className="report-link-about">{props.about}</span>
      <Icon name="chevron" />
    </>
  );
}
