// Checking the open book from end to end, with every document kept with it, while the rest of the
// app goes on. What is found is said in plain words, each kind once, with what to do about it.

import { useMutation, useQuery } from "@tanstack/react-query";
import { useEffect, useId, useState } from "react";
import { keys, useEngine, useProblems } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { ProgressBar } from "../../components/ProgressBar";
import { type BookCheckView, type Progress, toEngineError } from "../../engine";
import { formatMoment, readerLocale } from "../../format/amount";
import { describeError, type Translate, useT } from "../../i18n";
import { SOURCE_ADDRESS } from "../welcome/AboutDrawer";
import { describeProblem } from "./problems";

export function CheckBook(props: {
  /** Opens the choice of a copy to go back to. */
  onGoBack: () => void;
}) {
  const engine = useEngine();
  const problems = useProblems();
  const t = useT();
  const saying = useId();
  // Only the button asks for it. It goes on while other pages are open, and its answer stays until
  // the book is closed or taken back.
  const check = useQuery({
    queryKey: keys.check,
    queryFn: () => engine.checkBook(),
    enabled: false,
    gcTime: Number.POSITIVE_INFINITY,
  });
  const stop = useMutation({ mutationFn: () => engine.stopCheck(), onError: problems.report });
  const running = check.isFetching;
  const [progress, setProgress] = useState<Progress | null>(null);
  useEffect(() => {
    if (!running) {
      return;
    }
    setProgress(null);
    return engine.onCheckProgress(setProgress);
  }, [engine, running]);
  const stopped = check.isError && toEngineError(check.error).code === "check.stopped";
  // What an earlier check found says nothing of the one that is under way, or was stopped.
  const found = running || check.isError ? undefined : check.data;

  return (
    <div className="check-book">
      <p className="muted keeping-hint">{t("check.hint")}</p>
      <div className="keeping-actions">
        <button type="button" className="btn" {...oneAtATime(running, () => void check.refetch())}>
          <Icon name="checkCircle" />
          {t(check.data ? "check.again" : "check.start")}
        </button>
        {running && (
          <button
            type="button"
            className="btn"
            {...oneAtATime(stop.isPending, () => stop.mutate())}
          >
            {t("check.stop")}
          </button>
        )}
      </div>
      <div id={saying} role="status">
        {running
          ? t(progress === null ? "check.reading" : "check.documents")
          : stopped
            ? t("error.check.stopped")
            : found && <Verdict view={found} at={check.dataUpdatedAt} />}
      </div>
      {running && <ProgressBar labelledBy={saying} progress={progress} />}
      {check.isError && !running && !stopped && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, check.error)}</span>
        </div>
      )}
      {found && !found.healthy && <Problems view={found} onGoBack={props.onGoBack} />}
    </div>
  );
}

/** Each kind of problem that was found, in words. */
function described(t: Translate, view: BookCheckView) {
  return view.problems.map((group) => ({
    code: group.code,
    ...describeProblem(t, group, readerLocale()),
  }));
}

/** Whether anything is wrong, in one sentence. */
function Verdict(props: { view: BookCheckView; at: number }) {
  const t = useT();
  const { view } = props;
  const when = formatMoment(new Date(props.at).toISOString(), readerLocale());
  if (view.healthy) {
    return (
      <div className="banner banner-positive">
        <Icon name="check" />
        <span>
          {t("check.healthy", {
            transactions: view.transactions,
            documents: view.documents,
            when,
          })}
        </span>
      </div>
    );
  }
  const grave = described(t, view).some((problem) => problem.grave);
  return (
    <div className={grave ? "banner banner-negative" : "banner banner-warning"}>
      <Icon name={grave ? "error" : "warning"} />
      <span>{t(grave ? "check.found.grave" : "check.found.minor", { when })}</span>
    </div>
  );
}

function Problems(props: { view: BookCheckView; onGoBack: () => void }) {
  const t = useT();
  const problems = described(t, props.view);
  return (
    <>
      <ul className="problem-list">
        {problems.map((problem) => (
          <li key={problem.code}>
            <h3>
              <Icon name={problem.grave ? "error" : "warning"} />
              {problem.title}
            </h3>
            {problem.advice && <p>{problem.advice}</p>}
            {problem.places.length > 0 && (
              <ul className="problem-places">
                {problem.places.map((place, index) => (
                  // Two of them may read the same.
                  // biome-ignore lint/suspicious/noArrayIndexKey: the list never changes.
                  <li key={index}>{place}</li>
                ))}
                {problem.more > 0 && (
                  <li className="muted">{t("list.more", { count: problem.more })}</li>
                )}
              </ul>
            )}
          </li>
        ))}
      </ul>
      {problems.some((problem) => problem.grave) && (
        <>
          <p className="keeping-hint">{t("check.report", { address: SOURCE_ADDRESS })}</p>
          <div className="keeping-actions">
            <button type="button" className="btn" onClick={props.onGoBack}>
              <Icon name="restore" />
              {t("backups.goBack")}
            </button>
          </div>
        </>
      )}
    </>
  );
}
