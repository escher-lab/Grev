// Taking everything out of the open book, for other programs and for reading without Grev: where to,
// how far that has got, and in the end the new folder. It goes on while other pages are open.

import { skipToken, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type RefObject, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { ProgressBar } from "../../components/ProgressBar";
import { WithPath } from "../../components/Words";
import type { ExportedView, Progress } from "../../engine";
import { formatMoment, readerLocale } from "../../format/amount";
import { describeError, useT } from "../../i18n";

export function TakeOut() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const saying = useId();
  const start = useRef<HTMLButtonElement>(null);
  // Only choosing a folder starts it. What came of it stays until the book is closed.
  const taking = useQuery<ExportedView | null>({
    queryKey: keys.takenOut,
    queryFn: skipToken,
    gcTime: Number.POSITIVE_INFINITY,
  });
  const stop = useMutation({ mutationFn: () => engine.stopExport() });
  const choose = useMutation({
    mutationFn: () => engine.chooseExportPlace(t("takeOut.window")),
    onSuccess: (folder) => {
      if (folder !== null) {
        stop.reset();
        void queryClient.prefetchQuery({
          queryKey: keys.takenOut,
          queryFn: () => engine.takeOut(folder),
          // Each time is a new folder, whatever the last one holds.
          staleTime: 0,
          gcTime: Number.POSITIVE_INFINITY,
        });
      }
    },
  });
  const running = taking.isFetching;
  const [progress, setProgress] = useState<Progress | null>(null);
  useEffect(() => {
    if (!running) {
      return;
    }
    setProgress(null);
    return engine.onExportProgress(setProgress);
  }, [engine, running]);
  const stopping = stop.isPending || stop.isSuccess;
  const failure = running ? stop.error : (choose.error ?? taking.error);
  const taken = running || taking.isError ? undefined : taking.data;

  return (
    <section className="keeping-section" aria-labelledby="take-out">
      <h2 id="take-out">{t("takeOut.title")}</h2>
      <p className="muted keeping-hint">{t("takeOut.hint")}</p>
      <p className="muted keeping-hint">{t("takeOut.open")}</p>
      <div className="keeping-actions">
        <button
          ref={start}
          type="button"
          className="btn"
          {...oneAtATime(running || choose.isPending, () => choose.mutate())}
        >
          <Icon name="export" />
          {t("takeOut.start")}
        </button>
        {running && <Stop isBusy={stopping} onStop={() => stop.mutate()} beside={start} />}
      </div>
      <div id={saying} role="status" className="taken-out">
        {running
          ? t(stopping ? "takeOut.stopping" : "takeOut.going")
          : taken === null
            ? t("takeOut.stopped")
            : taken && <Done taken={taken} />}
      </div>
      {running && (
        <ProgressBar
          labelledBy={saying}
          progress={progress}
          {...(progress && { said: t("takeOut.percent", { figure: percent(progress) }) })}
        />
      )}
      {failure && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, failure)}</span>
        </div>
      )}
      {taken && <Show folder={taken.folder} />}
    </section>
  );
}

/** Stops it, for as long as it goes on. */
function Stop(props: {
  isBusy: boolean;
  onStop: () => void;
  beside: RefObject<HTMLButtonElement | null>;
}) {
  const t = useT();
  const button = useRef<HTMLButtonElement>(null);
  const { beside } = props;
  // It goes once that is over. Whoever was on it is left on the button beside it, so that the page
  // stays where it is, with what came of it in sight.
  useLayoutEffect(() => {
    const self = button.current;
    return () => {
      if (self === document.activeElement) {
        beside.current?.focus();
      }
    };
  }, [beside]);
  return (
    <button ref={button} type="button" className="btn" {...oneAtATime(props.isBusy, props.onStop)}>
      {t("takeOut.stop")}
    </button>
  );
}

/** How much is done, in per cent. It is a hundred only once all of it is. */
function percent({ done, all }: Progress): number {
  return all === 0 ? 0 : Math.floor((100 * done) / all);
}

/** What is in the new folder, what is not, and where it is. */
function Done(props: { taken: ExportedView }) {
  const t = useT();
  const { folder, transactions, documents, missing, damaged, at } = props.taken;
  return (
    <>
      <div className="banner banner-positive">
        <Icon name="check" />
        <span>
          {t("takeOut.done", { transactions, documents, when: formatMoment(at, readerLocale()) })}
        </span>
      </div>
      {missing + damaged > 0 && (
        <div className="banner banner-warning">
          <Icon name="warning" />
          <span>
            {missing > 0 && `${t("takeOut.missing", { count: missing })} `}
            {damaged > 0 && `${t("takeOut.damaged", { count: damaged })} `}
            {t("takeOut.named", { count: missing + damaged })}
          </span>
        </div>
      )}
      <p className="status keeping-folder">
        <Icon name="folder" />
        <span>
          <WithPath text={folder} />
        </span>
      </p>
    </>
  );
}

/** Opens the new folder in the system's own window. */
function Show(props: { folder: string }) {
  const engine = useEngine();
  const t = useT();
  const show = useMutation({ mutationFn: () => engine.showExport(props.folder) });
  return (
    <>
      <div className="keeping-actions">
        <button type="button" className="btn" {...oneAtATime(show.isPending, () => show.mutate())}>
          <Icon name="openOutside" />
          {t("takeOut.show")}
        </button>
      </div>
      {show.isError && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, show.error)}</span>
        </div>
      )}
    </>
  );
}
