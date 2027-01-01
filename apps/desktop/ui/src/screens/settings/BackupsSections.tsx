// The book's copies, and the second place they go to. Copies are made by themselves; here is when
// the latest was made, what got in the way if something did, and what a person can do: make one
// now, go back to one, and choose where else they go.
//
// Choosing a place answers at once, and what there is is then brought there as a step of its own,
// which can take a while the first time.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { WithPath } from "../../components/Words";
import { type BackupsView, type SecondPlaceView, toEngineError } from "../../engine";
import { formatMoment, readerLocale } from "../../format/amount";
import { describeError, type Translate, useT } from "../../i18n";
import { copyName } from "../backups/words";
import { fileSize } from "../documents/words";
import { useAnnouncement } from "../inbox/InboxFrame";

export function BackupsSections(props: { onGoBack: () => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const backups = useQuery({ queryKey: keys.backups, queryFn: () => engine.backups() });
  const view = backups.data;
  const place = view?.secondPlace;
  const [failure, setFailure] = useState<unknown>(null);
  const [placeFailure, setPlaceFailure] = useState<unknown>(null);
  const [said, say] = useAnnouncement();
  const [placeSaid, sayOfPlace] = useAnnouncement();
  const show = (now: BackupsView) => {
    queryClient.setQueryData(keys.backups, now);
  };
  const askAgain = () => queryClient.invalidateQueries({ queryKey: keys.backups });

  const bring = useMutation({
    mutationFn: () => engine.bringToSecondPlace(),
    onMutate: () => setPlaceFailure(null),
    onSuccess: show,
    onError: (error) => {
      // What got in the way there is kept, and shown with the place itself.
      if (toEngineError(error).code !== "backup.place") {
        setPlaceFailure(error);
      }
      void askAgain();
    },
  });
  const make = useMutation({
    mutationFn: () => engine.makeBackup(),
    onMutate: () => setFailure(null),
    onSuccess: (now) => {
      show(now);
      say(t("backups.made"));
      if (now.secondPlace) {
        bring.mutate();
      }
    },
    onError: (error) => {
      setFailure(error);
      void askAgain();
    },
  });
  const choose = useMutation({
    mutationFn: () => engine.chooseSecondPlace(t("place.window")),
    onMutate: () => setPlaceFailure(null),
    onSuccess: (now) => {
      if (now) {
        show(now);
        bring.mutate();
      }
    },
    onError: setPlaceFailure,
  });
  const leave = useMutation({
    mutationFn: (_folder: string) => engine.leaveSecondPlace(),
    onMutate: () => setPlaceFailure(null),
    onSuccess: (now, folder) => {
      show(now);
      sayOfPlace(t("place.left", { folder }));
    },
    onError: setPlaceFailure,
  });

  return (
    <>
      <section className="keeping-section" aria-labelledby="backups">
        <h2 id="backups">{t("backups.title")}</h2>
        <p className="muted keeping-hint">{t("backups.hint")}</p>
        {backups.isError ? (
          <Failure t={t} error={backups.error} />
        ) : view ? (
          <Copies t={t} view={view} />
        ) : (
          <p role="status">{t("backups.loading")}</p>
        )}
        {failure ? <Failure t={t} error={failure} /> : null}
        <div className="keeping-actions">
          <button
            type="button"
            className="btn btn-primary"
            {...oneAtATime(make.isPending, () => make.mutate())}
          >
            <Icon name="copy" />
            {t("backups.make")}
          </button>
          <button
            type="button"
            className="btn"
            disabled={!view || view.copies.length === 0}
            onClick={props.onGoBack}
          >
            <Icon name="restore" />
            {t("backups.goBack")}
          </button>
          <span className="settings-said" role="status">
            {make.isPending ? t("backups.making") : said}
          </span>
        </div>
        <p className="muted keeping-hint">{t("backups.kept")}</p>
      </section>

      <section className="keeping-section" aria-labelledby="second-place">
        <h2 id="second-place">{t("place.title")}</h2>
        <p className="muted keeping-hint">{t("place.hint")}</p>
        <p className="muted keeping-hint">{t("place.open")}</p>
        {place && (
          <dl className="settings-facts">
            <dt>{t("place.folder")}</dt>
            <dd>
              <WithPath text={place.bookFolder} />
            </dd>
          </dl>
        )}
        <div role="status">
          {place ? (
            <PlaceState t={t} place={place} bringing={bring.isPending || place.busy} />
          ) : (
            placeSaid
          )}
        </div>
        {placeFailure ? <Failure t={t} error={placeFailure} /> : null}
        <div className="keeping-actions">
          {place && (
            <button
              type="button"
              className="btn"
              {...oneAtATime(bring.isPending, () => bring.mutate())}
            >
              <Icon name="refresh" />
              {t(place.trouble === null ? "place.bring" : "place.tryAgain")}
            </button>
          )}
          <button
            type="button"
            className="btn"
            disabled={!view}
            {...oneAtATime(choose.isPending, () => choose.mutate())}
          >
            <Icon name="folder" />
            {t(place ? "place.another" : "place.choose")}
          </button>
          {place && (
            <button
              type="button"
              className="btn btn-ghost"
              {...oneAtATime(leave.isPending, () => leave.mutate(place.folder))}
            >
              {t("place.leave")}
            </button>
          )}
        </div>
      </section>
    </>
  );
}

function Failure(props: { t: Translate; error: unknown }) {
  return (
    <div className="banner banner-negative" role="alert">
      <Icon name="error" />
      <span>{describeError(props.t, props.error)}</span>
    </div>
  );
}

/** The copies there are: the latest, how many, how large, and where. */
function Copies(props: { t: Translate; view: BackupsView }) {
  const { t, view } = props;
  const locale = readerLocale();
  const latest = view.copies.find((copy) => copy.readable);
  return (
    <>
      {view.failing !== null && (
        <div className="banner banner-warning" role="status">
          <Icon name="warning" />
          <span>{t("backups.failing", { why: t("backup.why", { reason: view.failing }) })}</span>
        </div>
      )}
      {latest ? (
        <p className={latest.unchangedSince ? "status status-positive" : "status"}>
          <Icon name={latest.unchangedSince ? "checkCircle" : "history"} />
          <span>
            {t(latest.unchangedSince ? "backups.latest.unchanged" : "backups.latest.changed", {
              when: copyName(latest, locale),
            })}
          </span>
        </p>
      ) : (
        <p className="status">
          <Icon name="none" />
          <span>{t("backups.none")}</span>
        </p>
      )}
      {view.copies.length > 0 && (
        <dl className="settings-facts">
          <dt>{t("backups.count")}</dt>
          <dd>
            {t("backups.count.value", {
              count: view.copies.length,
              size: fileSize(t, view.kilobytes * 1024, locale),
            })}
          </dd>
          <dt>{t("backups.folder")}</dt>
          <dd>
            <WithPath text={view.folder} />
          </dd>
        </dl>
      )}
    </>
  );
}

/** Whether everything is in the second place, and if not, what is in the way. */
function PlaceState(props: { t: Translate; place: SecondPlaceView; bringing: boolean }) {
  const { t, place } = props;
  if (props.bringing) {
    return (
      <p className="status">
        <Icon name="refresh" />
        <span>{t("place.bringing")}</span>
      </p>
    );
  }
  const reached =
    place.reachedAt === null
      ? t("place.never")
      : t("place.reached", { when: formatMoment(place.reachedAt, readerLocale()) });
  if (place.trouble !== null) {
    return (
      <div className="banner banner-warning">
        <Icon name="warning" />
        <span>
          {t("place.trouble", { why: t("place.why", { reason: place.trouble }) })} {reached}
        </span>
      </div>
    );
  }
  return (
    <p className={place.reachedAt === null ? "status" : "status status-positive"}>
      <Icon name={place.reachedAt === null ? "none" : "checkCircle"} />
      <span>{reached}</span>
    </p>
  );
}
