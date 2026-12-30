// New versions of Grev, in the settings and under "About Grev": whether it may look for them, when it
// last did, and looking now. The second is there because a book of a newer version cannot be opened,
// and without a book there are no settings. Where there are none to look for, there is nothing here.

import { useId, useState } from "react";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import type { UpdateOffer, UpdatesView } from "../../engine";
import { formatMoment, readerLocale } from "../../format/amount";
import { describeError, type Translate, useT } from "../../i18n";
import { UpdateDrawer } from "./UpdateDrawer";
import { useUpdates, useUpdatesChange } from "./useUpdates";

export function NewVersions(props: { heading: "h2" | "h3"; className: string }) {
  const { heading: Title, className } = props;
  const t = useT();
  const title = useId();
  const known = useUpdates().data;
  const [seen, setSeen] = useState<UpdateOffer | null>(null);
  const look = useUpdatesChange((engine) => engine.lookForUpdate());
  const allow = useUpdatesChange<boolean>((engine, allowed) => engine.allowUpdates(allowed));
  if (!known) {
    return null;
  }
  const failure = look.error ?? allow.error;
  return (
    <section className={className} aria-labelledby={title}>
      <Title id={title}>{t("versions.title")}</Title>
      <p className="muted keeping-hint">{t("versions.hint")}</p>
      <label className="check">
        <input
          type="checkbox"
          checked={known.allowed === true}
          onChange={(event) => {
            look.reset();
            allow.mutate(event.target.checked);
          }}
        />
        {t("versions.daily")}
      </label>
      <p role="status">{look.isPending ? t("versions.looking") : inWords(t, known)}</p>
      {failure !== null && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, failure)}</span>
        </div>
      )}
      <div className="keeping-actions">
        <button
          type="button"
          className="btn"
          {...oneAtATime(look.isPending, () => {
            allow.reset();
            look.mutate();
          })}
        >
          <Icon name="refresh" />
          {t("versions.look")}
        </button>
        {known.offer && (
          <button type="button" className="btn" onClick={() => setSeen(known.offer)}>
            <Icon name="export" />
            {t("update.see")}
          </button>
        )}
      </div>
      <UpdateDrawer offer={seen} running={known.version} onClose={() => setSeen(null)} />
    </section>
  );
}

/** Which version there is, and what came of looking for a later one. */
function inWords(t: Translate, { version, lookedAt, offer }: UpdatesView): string {
  if (offer) {
    return t("versions.newer", { version, newer: offer.version });
  }
  const now = t("versions.now", { version });
  return lookedAt === null
    ? now
    : `${now} ${t("versions.none", { when: formatMoment(lookedAt, readerLocale()) })}`;
}
