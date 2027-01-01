// What is said of new versions across the top of a screen: first the question whether Grev may look for
// them, and later each one that it finds. Neither takes the focus away from what somebody is doing.

import { useId, useState } from "react";
import { useProblems } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import type { UpdateOffer } from "../../engine";
import { useT } from "../../i18n";
import { UpdateDrawer } from "./UpdateDrawer";
import { useUpdates, useUpdatesChange } from "./useUpdates";

export function UpdateBanner(props: {
  /** Whether it asks if Grev may look, which it does once a book is open. */
  asks: boolean;
}) {
  const problems = useProblems();
  const t = useT();
  const question = useId();
  const known = useUpdates().data;
  const [seen, setSeen] = useState<UpdateOffer | null>(null);
  const allow = useUpdatesChange<boolean>(
    (engine, allowed) => engine.allowUpdates(allowed),
    problems.report,
  );
  const putOff = useUpdatesChange((engine) => engine.putOffUpdate(), problems.report);
  if (!known) {
    return null;
  }
  const offer = known.allowed && known.offer && !known.offer.putOff ? known.offer : null;
  return (
    <>
      {props.asks && known.allowed === null && (
        <section className="banner shell-banner" aria-labelledby={question}>
          <Icon name="question" />
          <span>
            <strong id={question}>{t("update.ask")}</strong> {t("update.ask.about")}
          </span>
          <button
            type="button"
            className="btn"
            {...oneAtATime(allow.isPending, () => allow.mutate(true))}
          >
            {t("update.ask.yes")}
          </button>
          <button
            type="button"
            className="btn"
            {...oneAtATime(allow.isPending, () => allow.mutate(false))}
          >
            {t("update.ask.no")}
          </button>
        </section>
      )}
      {/* It is there before there is anything to say, so that a screen reader hears it. */}
      <div role="status">
        {offer && (
          <div className="banner shell-banner">
            <Icon name="export" />
            <span>{t("update.out", { version: offer.version })}</span>
            <button type="button" className="btn" onClick={() => setSeen(offer)}>
              {t("update.see")}
            </button>
            <button
              type="button"
              className="btn btn-ghost"
              {...oneAtATime(putOff.isPending, () => putOff.mutate())}
            >
              {t("update.later")}
            </button>
          </div>
        )}
      </div>
      <UpdateDrawer offer={seen} running={known.version} onClose={() => setSeen(null)} />
    </>
  );
}
