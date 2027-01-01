// Adding a security, or changing one: its symbol, name and exchange, how finely a holding of it
// divides, and how its prices are found. Where prices are fetched from the internet, its symbol
// at EODHD can be found by its name or ISIN. One that nothing holds or prices can be deleted.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type KeyboardEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import type { SecurityInput, SecurityView, SymbolFound } from "../../engine";
import { describeError, useT } from "../../i18n";

/** A security as the drawer holds it. */
export interface SecurityDraft {
  /** The security being changed; absent for a new one. */
  id?: string;
  code: string;
  name: string;
  exchange: string;
  places: string;
  identifier: string;
  quoteSymbol: string;
  /** The currency the price service quotes it in, such as GBX for pence. */
  quoteCurrency: string;
  fetch: boolean;
  /** Whether nothing holds or prices it, so it can be deleted. */
  deletable?: boolean;
}

export function securityDraftOf(security: SecurityView): SecurityDraft {
  return {
    id: security.commodity.id,
    code: security.commodity.code,
    name: security.commodity.name,
    exchange: security.exchange,
    places: String(security.commodity.scale),
    identifier: security.identifier,
    quoteSymbol: security.quoteSymbol,
    quoteCurrency: security.quoteCurrency,
    fetch: security.fetch,
    deletable: security.deletable,
  };
}

export function SecurityDrawer(props: {
  draft: SecurityDraft | null;
  onClose: () => void;
  /** Called once saved or deleted, with words to announce. */
  onDone: (text: string) => void;
  /** Hears that the security is being deleted, or is to stay after all. */
  onDeleting?: (deleting: boolean) => void;
  /** Hears of it in place of `onDone` once the security is deleted, and the page with it. */
  onDeleted?: (text: string) => void;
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
          {props.draft && <SecurityForm {...props} draft={props.draft} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function SecurityForm(props: {
  draft: SecurityDraft;
  onClose: () => void;
  onDone: (text: string) => void;
  onDeleting?: (deleting: boolean) => void;
  onDeleted?: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const ids = {
    code: useId(),
    name: useId(),
    exchange: useId(),
    places: useId(),
    identifier: useId(),
    quote: useId(),
    quoteCurrency: useId(),
  };
  const [draft, setDraft] = useState(props.draft);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const change = (patch: Partial<SecurityDraft>) =>
    setDraft((current) => ({ ...current, ...patch }));
  const editing = draft.id !== undefined;

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    const security: SecurityInput = {
      code: draft.code.trim(),
      name: draft.name.trim() || draft.code.trim(),
      exchange: draft.exchange.trim(),
      places: Number.parseInt(draft.places, 10) || 0,
      identifier: draft.identifier.trim(),
      quoteSymbol: draft.quoteSymbol.trim(),
      quoteCurrency: draft.quoteCurrency.trim(),
      fetch: draft.fetch,
    };
    try {
      await engine.dispatch(
        draft.id
          ? { type: "editSecurity", id: draft.id, security }
          : { type: "createSecurity", ...security },
      );
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("security.saved", { code: security.code }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    if (!draft.id) {
      return;
    }
    setConfirming(false);
    props.onDeleting?.(true);
    try {
      await engine.dispatch({ type: "deleteSecurity", id: draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onClose();
      (props.onDeleted ?? props.onDone)(t("security.deleted", { code: props.draft.code }));
    } catch (error) {
      props.onDeleting?.(false);
      setProblem(error);
    }
  }

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {editing ? t("security.title.edit", { code: props.draft.code }) : t("security.title.new")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("security.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <form id={formId} className="body" onSubmit={save}>
        <div className="field">
          <label htmlFor={ids.code}>{t("security.code")}</label>
          <input
            id={ids.code}
            type="text"
            required
            // biome-ignore lint/a11y/noAutofocus: the drawer was opened to write this.
            autoFocus
            autoComplete="off"
            aria-describedby={`${ids.code}-hint`}
            value={draft.code}
            onChange={(event) => change({ code: event.target.value })}
          />
          <span id={`${ids.code}-hint`} className="field-hint">
            {t("security.code.hint")}
          </span>
        </div>
        <div className="field">
          <label htmlFor={ids.name}>{t("security.name")}</label>
          <input
            id={ids.name}
            type="text"
            autoComplete="off"
            value={draft.name}
            onChange={(event) => change({ name: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor={ids.exchange}>{t("security.exchange")}</label>
          <input
            id={ids.exchange}
            type="text"
            autoComplete="off"
            aria-describedby={`${ids.exchange}-hint`}
            value={draft.exchange}
            onChange={(event) => change({ exchange: event.target.value })}
          />
          <span id={`${ids.exchange}-hint`} className="field-hint">
            {t("security.exchange.hint")}
          </span>
        </div>
        <div className="field">
          <label htmlFor={ids.places}>{t("security.places")}</label>
          <input
            id={ids.places}
            type="number"
            min={0}
            max={12}
            required
            aria-describedby={`${ids.places}-hint`}
            value={draft.places}
            onChange={(event) => change({ places: event.target.value })}
          />
          <span id={`${ids.places}-hint`} className="field-hint">
            {t("security.places.hint")}
          </span>
        </div>
        <div className="field">
          <label htmlFor={ids.identifier}>{t("security.identifier")}</label>
          <input
            id={ids.identifier}
            type="text"
            autoComplete="off"
            value={draft.identifier}
            onChange={(event) => change({ identifier: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor={ids.quote}>{t("security.quoteSymbol")}</label>
          <input
            id={ids.quote}
            type="text"
            autoComplete="off"
            aria-describedby={`${ids.quote}-hint`}
            value={draft.quoteSymbol}
            onChange={(event) => change({ quoteSymbol: event.target.value })}
          />
          <span id={`${ids.quote}-hint`} className="field-hint">
            {t("security.quoteSymbol.hint")}
          </span>
        </div>
        <div className="field">
          <label htmlFor={ids.quoteCurrency}>{t("security.quoteCurrency")}</label>
          <input
            id={ids.quoteCurrency}
            type="text"
            autoComplete="off"
            aria-describedby={`${ids.quoteCurrency}-hint`}
            value={draft.quoteCurrency}
            onChange={(event) => change({ quoteCurrency: event.target.value })}
          />
          <span id={`${ids.quoteCurrency}-hint`} className="field-hint">
            {t("security.quoteCurrency.hint")}
          </span>
        </div>
        <FindSymbol
          words={draft.identifier.trim() || draft.name.trim() || draft.code.trim()}
          onUse={(found) =>
            change({
              quoteSymbol: found.symbol,
              quoteCurrency: found.currency,
              identifier: draft.identifier.trim() === "" ? found.isin : draft.identifier,
            })
          }
        />
        <label className="check">
          <input
            type="checkbox"
            checked={draft.fetch}
            onChange={(event) => change({ fetch: event.target.checked })}
          />
          <span>
            {t("security.fetch")}
            <span className="field-hint budget-hint">{t("security.fetch.hint")}</span>
          </span>
        </label>

        {editing && !draft.deletable && <p className="field-hint">{t("security.inUse")}</p>}

        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </form>

      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("security.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("security.cancel")}
        </button>
        {editing && draft.deletable && (
          <button type="button" className="btn btn-danger" onClick={() => setConfirming(true)}>
            {t("security.delete")}
          </button>
        )}
      </footer>
      <ConfirmDialog
        isOpen={confirming}
        title={t("security.confirm.title", { code: props.draft.code })}
        body={t("security.confirm.body")}
        confirmLabel={t("security.delete")}
        cancelLabel={t("security.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setConfirming(false)}
      />
    </>
  );
}

/**
 * Finding a security's symbol at EODHD by its name or ISIN: offered only where prices are
 * fetched from the internet, with a key saved, since each search is one of the day's calls.
 * It sits inside the security's form, so it has no form of its own: Enter searches.
 */
function FindSymbol(props: { words: string; onUse: (found: SymbolFound) => void }) {
  const engine = useEngine();
  const t = useT();
  const ids = { words: useId(), title: useId() };
  const fetching = useQuery({
    queryKey: keys.fetchSettings,
    queryFn: () => engine.fetchSettings(),
  });
  const [open, setOpen] = useState(false);
  const [words, setWords] = useState("");
  const [found, setFound] = useState<SymbolFound[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<unknown>(null);
  const [status, setStatus] = useState("");
  const view = fetching.data;
  if (!view?.settings.on || !view.keySaved) {
    return null;
  }

  async function search() {
    if (words.trim() === "") {
      return;
    }
    setProblem(null);
    setBusy(true);
    setStatus(t("security.find.searching"));
    try {
      const answer = await engine.searchSymbols(words.trim());
      setFound(answer);
      setStatus(answer.length === 0 ? t("security.find.none") : "");
    } catch (error) {
      setFound(null);
      setStatus("");
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter") {
      // Enter here searches; it does not save the security.
      event.preventDefault();
      void search();
    }
  }

  if (!open) {
    return (
      <div>
        <button
          type="button"
          className="btn"
          onClick={() => {
            setWords(props.words);
            setOpen(true);
          }}
        >
          <Icon name="search" />
          {t("security.find")}
        </button>
      </div>
    );
  }
  return (
    <section className="find-symbol" aria-labelledby={ids.title}>
      <h3 id={ids.title}>{t("security.find")}</h3>
      <div className="find-symbol-row">
        <div className="field">
          <label htmlFor={ids.words}>{t("security.find.words")}</label>
          <input
            id={ids.words}
            type="text"
            autoComplete="off"
            aria-describedby={`${ids.words}-hint`}
            value={words}
            onChange={(event) => setWords(event.target.value)}
            onKeyDown={onKeyDown}
          />
        </div>
        <button
          type="button"
          className="btn"
          disabled={busy || words.trim() === ""}
          onClick={() => void search()}
        >
          <Icon name="search" />
          {t("security.find.search")}
        </button>
      </div>
      <span id={`${ids.words}-hint`} className="field-hint">
        {t("security.find.hint")}
      </span>
      {found !== null && found.length > 0 && (
        <table className="table">
          <caption className="sr-only">{t("security.find.caption")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("security.find.symbol")}</th>
              <th scope="col">{t("security.find.name")}</th>
              <th scope="col">{t("security.find.currency")}</th>
              <th scope="col">
                <span className="sr-only">{t("security.find.action")}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {found.slice(0, 10).map((one) => (
              <tr key={one.symbol}>
                <td>{one.symbol}</td>
                <td>
                  {one.name} <span className="muted">{one.kind}</span>
                </td>
                <td>{one.currency}</td>
                <td>
                  <button
                    type="button"
                    className="btn find-symbol-use"
                    aria-label={t("security.find.use", { symbol: one.symbol })}
                    onClick={() => {
                      props.onUse(one);
                      setStatus(
                        t("security.find.used", { symbol: one.symbol, currency: one.currency }),
                      );
                    }}
                  >
                    {t("security.find.useShort")}
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {problem !== null && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, problem)}</span>
        </div>
      )}
      <p className="fetch-status" role="status">
        {status}
      </p>
    </section>
  );
}
