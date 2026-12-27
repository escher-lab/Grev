// How far something long has got: a bar, and how many of how many. Until there is something to
// count, the bar only says that it goes on.
//
// What is being done is said beside it, in an element that is there before it starts, so that a
// screen reader hears it change. The count is not read out, as it changes all the time.

import type { Progress } from "../engine";
import { useT } from "../i18n";

export function ProgressBar(props: {
  /** The id of the element that says what is being done. */
  labelledBy: string;
  progress: Progress | null;
  /** How much is done, in words, where that is not a number of things. */
  said?: string;
}) {
  const t = useT();
  const { progress } = props;
  const counted = progress !== null && progress.all > 0;
  return (
    <div className="progress-line">
      <progress
        aria-labelledby={props.labelledBy}
        {...(counted ? { max: progress.all, value: progress.done } : {})}
      />
      {counted && (
        <span className="muted">
          {props.said ?? t("progress.count", { done: progress.done, all: progress.all })}
        </span>
      )}
    </div>
  );
}
