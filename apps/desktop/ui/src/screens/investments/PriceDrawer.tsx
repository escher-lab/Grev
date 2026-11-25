// Typing a price, or changing one: the day, what one unit was worth, and in which currency. A
// price changed to another day takes the old one's place.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { CommodityView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { evaluateFigure, formatDate } from "../../format/entry";
import { describeError, useT } from "../../i18n";

/** The most decimal places a typed price keeps. */
const PRICE_PLACES = 12;

/** A price as the drawer holds it. */
export interface PriceDraft {
  /** The price being changed; absent for a new one. */
  replaces?: string;
  /** YYYY-MM-DD. */
  date: string;
  /** As typed, or as the engine gave it. */
  price: string;
  /** The currency's id. */
  currency: string;
}

export function PriceDrawer(props: {
  draft: PriceDraft | null;
  commodity: CommodityView;
  currencies: readonly CommodityView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.draft !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer">
          {props.draft && <PriceForm {...props} draft={props.draft} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function PriceForm(props: {
  draft: PriceDraft;
  commodity: CommodityView;
  currencies: readonly CommodityView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const ids = { date: useId(), price: useId(), currency: useId() };
  const [draft, setDraft] = useState(props.draft);
  const [problem, setProblem] = useState<unknown>(null);
  const [unreadable, setUnreadable] = useState(false);
  const [busy, setBusy] = useState(false);
  const change = (patch: Partial<PriceDraft>) => setDraft((current) => ({ ...current, ...patch }));
  const code = props.commodity.code;

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    const price = evaluateFigure(draft.price, PRICE_PLACES, locale);
    if (price === null || price.startsWith("-") || /^0*\.?0*$/.test(price)) {
      setUnreadable(true);
      return;
    }
    setUnreadable(false);
    setBusy(true);
    try {
      await engine.dispatch({
        type: "setPrice",
        commodity: props.commodity.id,
        currency: draft.currency,
        date: draft.date,
        price,
        ...(draft.replaces ? { replaces: draft.replaces } : {}),
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("price.saved", { code, date: formatDate(draft.date, locale) }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t(draft.replaces ? "price.title.edit" : "price.title.new", { code })}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("price.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <form id={formId} className="body" onSubmit={save}>
        <div className="field">
          <label htmlFor={ids.date}>{t("price.date")}</label>
          <input
            id={ids.date}
            type="date"
            required
            value={draft.date}
            onChange={(event) => change({ date: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor={ids.price}>{t("price.value", { code })}</label>
          <input
            id={ids.price}
            type="text"
            inputMode="decimal"
            required
            // biome-ignore lint/a11y/noAutofocus: the drawer was opened to write this.
            autoFocus
            autoComplete="off"
            aria-invalid={unreadable || undefined}
            aria-describedby={unreadable ? `${ids.price}-error` : `${ids.price}-hint`}
            value={draft.price}
            onChange={(event) => change({ price: event.target.value })}
          />
          {unreadable ? (
            <span id={`${ids.price}-error`} className="field-error">
              {t("price.unreadable")}
            </span>
          ) : (
            <span id={`${ids.price}-hint`} className="field-hint">
              {t("price.value.hint")}
            </span>
          )}
        </div>
        <div className="field">
          <label htmlFor={ids.currency}>{t("price.currency")}</label>
          <select
            id={ids.currency}
            value={draft.currency}
            onChange={(event) => change({ currency: event.target.value })}
          >
            {props.currencies.map((currency) => (
              <option key={currency.id} value={currency.id}>
                {currency.code}
              </option>
            ))}
          </select>
        </div>

        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </form>

      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("price.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("price.cancel")}
        </button>
      </footer>
    </>
  );
}
