// The book that should have opened and did not: which one it is, why, and what can be done about it.
// It is tried again, taken back to one of its copies, or made anew from its second place. Putting
// it away only takes it off this screen.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon, type IconName } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { WithPath } from "../../components/Words";
import type { BookTrouble } from "../../engine";
import { describeError, type MessageId, useT } from "../../i18n";
import { GoBackDrawer } from "../backups/GoBackDrawer";
import { canChoose } from "../backups/words";

/** One thing that can be done about it. */
interface Way {
  icon: IconName;
  words: MessageId;
  go: () => void;
}

export function Trouble(props: {
  trouble: BookTrouble;
  /** Whether something else is under way on the screen. */
  isBusy: boolean;
  /** Looks for the book's copies in a folder, to bring it back from one of them. */
  onBringBack: (folder: string) => void;
}) {
  const { trouble } = props;
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const title = useId();
  const [goingBack, setGoingBack] = useState(false);

  const retry = useMutation({
    mutationFn: () => engine.retryBook(),
    onSuccess: (session) => queryClient.setQueryData(keys.session, session),
  });
  const putAway = useMutation({
    mutationFn: () => engine.closeBook(),
    onSuccess: (session) => queryClient.setQueryData(keys.session, session),
  });
  const busy = props.isBusy || retry.isPending || putAway.isPending;
  const failure = retry.error ?? putAway.error;
  const { secondPlace } = trouble;

  const again: Way = { icon: "refresh", words: "app.retry", go: () => retry.mutate() };
  const copies: Way[] = [];
  if (trouble.copies.some(canChoose)) {
    copies.push({ icon: "restore", words: "trouble.goBack", go: () => setGoingBack(true) });
  }
  if (secondPlace !== null) {
    copies.push({
      icon: "copy",
      words: "trouble.bringBack",
      go: () => props.onBringBack(secondPlace),
    });
  }
  // A damaged file is not mended by trying again, but a copy takes its place.
  const isDamaged = ["book.damaged", "store.corrupt"].includes(trouble.error.code);
  const ways = isDamaged ? [...copies, again] : [again, ...copies];

  return (
    <section className="trouble" aria-labelledby={title}>
      <h1 id={title}>{t("trouble.title", { name: trouble.name })}</h1>
      <div className="banner banner-negative" role="alert">
        <Icon name="error" />
        <span>
          {trouble.gone ? (
            <WithPath text={t("trouble.gone", { folder: trouble.folder })} />
          ) : (
            describeError(t, trouble.error)
          )}
        </span>
      </div>
      {!trouble.gone && (
        <p>
          <WithPath text={t("trouble.folder", { folder: trouble.folder })} />
        </p>
      )}
      {trouble.error.code === "backup.failed" && <p>{t("trouble.notUpgraded")}</p>}
      <div className="keeping-actions">
        {ways.map(({ icon, words, go }, index) => (
          <button
            key={words}
            type="button"
            className={index === 0 ? "btn btn-primary" : "btn"}
            {...oneAtATime(busy, go)}
          >
            <Icon name={icon} />
            {t(words)}
          </button>
        ))}
        <button
          type="button"
          className="btn btn-ghost"
          {...oneAtATime(busy, () => putAway.mutate())}
        >
          {t("trouble.putAway")}
        </button>
      </div>
      <p role="status">
        {retry.isPending ? t("app.loading") : retry.data?.book === null ? t("trouble.still") : ""}
      </p>
      {failure && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, failure)}</span>
        </div>
      )}
      <p className="muted">{t("trouble.putAway.hint")}</p>
      <GoBackDrawer
        isOpen={goingBack}
        onClose={() => setGoingBack(false)}
        copies={trouble.copies}
        didNotOpen
      />
    </section>
  );
}
