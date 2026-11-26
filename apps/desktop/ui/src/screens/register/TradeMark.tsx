// Saying what a transaction typed or brought in was: a split, a merger, a spin-off or a move.
// Until it is marked, the lots read such a transaction by its shape, as a sale and a
// purchase. Marking changes none of its splits, only how its shares' lots follow it.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { MarkKind, TransactionView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { evaluateFigure } from "../../format/entry";
import { describeError, type MessageId, useT } from "../../i18n";

/** What a transaction can be marked as, in the order they are offered. */
const MARKS: MarkKind[] = ["none", "split", "merger", "spin_off", "move"];

/**
 * Whether a transaction can be marked: it moves shares, and was not entered as a trade. A gain
 * GnuCash posted, or a dividend's marker, moves none.
 */
export function canMark(view: TransactionView): boolean {
  const movesShares = view.splits.some(
    (split) => split.commodity.kind !== "currency" && !/^-?0*\.?0*$/.test(split.quantity),
  );
  return movesShares && (view.trade === null || view.marked);
}

export function TradeMark({ view }: { view: TransactionView }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const id = useId();
  const current: MarkKind = view.marked && view.trade !== null ? markOf(view.trade) : "none";
  const [kind, setKind] = useState<MarkKind>(current);
  const [ratioNew, setRatioNew] = useState("");
  const [ratioOld, setRatioOld] = useState("");
  const [costShare, setCostShare] = useState("");
  const [problem, setProblem] = useState<unknown>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const locale = readerLocale();
  const share = costShare.trim() === "" ? null : evaluateFigure(costShare, 12, locale);
  const unreadable = costShare.trim() !== "" && share === null;

  async function save(event: FormEvent) {
    event.preventDefault();
    // A second press while saving does nothing. The button stays enabled throughout, so the
    // focus stays on it, inside the drawer, and Escape still closes the drawer.
    if (busy || unreadable) {
      return;
    }
    setProblem(null);
    setSaved(false);
    setBusy(true);
    try {
      await engine.dispatch({
        type: "markTrade",
        id: view.id,
        kind,
        ...(kind === "split" && ratioNew.trim() !== "" ? { ratioNew: ratioNew.trim() } : {}),
        ...(kind === "split" && ratioOld.trim() !== "" ? { ratioOld: ratioOld.trim() } : {}),
        ...(kind === "spin_off" && share !== null ? { costShare: trimZeros(share) } : {}),
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setSaved(true);
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="trade-mark" aria-labelledby={`${id}-title`}>
      <h3 id={`${id}-title`}>{t("mark.title")}</h3>
      <p className="field-hint">{t("mark.hint")}</p>
      <form className="trade-mark-form" onSubmit={save}>
        <div className="field">
          <label htmlFor={`${id}-kind`}>{t("mark.kind")}</label>
          <select
            id={`${id}-kind`}
            value={kind}
            onChange={(event) => {
              setKind(event.target.value as MarkKind);
              setSaved(false);
            }}
          >
            {MARKS.map((option) => (
              <option key={option} value={option}>
                {t(`mark.kind.${option}` as MessageId)}
              </option>
            ))}
          </select>
        </div>
        {kind === "split" && (
          <>
            <div className="trade-row">
              <div className="field">
                <label htmlFor={`${id}-new`}>{t("mark.ratioNew")}</label>
                <input
                  id={`${id}-new`}
                  type="text"
                  inputMode="numeric"
                  autoComplete="off"
                  aria-describedby={`${id}-ratio`}
                  value={ratioNew}
                  onChange={(event) => setRatioNew(event.target.value)}
                />
              </div>
              <div className="field">
                <label htmlFor={`${id}-old`}>{t("mark.ratioOld")}</label>
                <input
                  id={`${id}-old`}
                  type="text"
                  inputMode="numeric"
                  autoComplete="off"
                  aria-describedby={`${id}-ratio`}
                  value={ratioOld}
                  onChange={(event) => setRatioOld(event.target.value)}
                />
              </div>
            </div>
            <p id={`${id}-ratio`} className="field-hint">
              {t("mark.ratio.hint")}
            </p>
          </>
        )}
        {kind === "spin_off" && (
          <div className="field">
            <label htmlFor={`${id}-share`}>{t("mark.costShare")}</label>
            <input
              id={`${id}-share`}
              type="text"
              inputMode="decimal"
              autoComplete="off"
              aria-invalid={unreadable || undefined}
              aria-describedby={`${id}-share-hint`}
              value={costShare}
              onChange={(event) => setCostShare(event.target.value)}
            />
            <span id={`${id}-share-hint`} className={unreadable ? "field-error" : "field-hint"}>
              {t(unreadable ? "trade.unreadable" : "mark.costShare.hint")}
            </span>
          </div>
        )}
        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
        {saved && (
          <div className="banner banner-positive" role="status">
            <Icon name="check" />
            <span>{t("mark.saved", { description: view.description })}</span>
          </div>
        )}
        <div>
          <button type="submit" className="btn" aria-disabled={busy || undefined}>
            {t("mark.save")}
          </button>
        </div>
      </form>
    </section>
  );
}

/** A kind of trade as a mark: only those a mark can say. */
function markOf(kind: string): MarkKind {
  return MARKS.includes(kind as MarkKind) ? (kind as MarkKind) : "none";
}

/** Canonical decimal text without the zeros that end its decimals. */
function trimZeros(text: string): string {
  return text.includes(".") ? text.replace(/0+$/, "").replace(/\.$/, "") : text;
}
