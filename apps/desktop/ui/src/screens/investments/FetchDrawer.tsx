// Prices from the internet. Off for every book until the person turns it on here, and the
// drawer says what would be sent, and to whom, before anything is: to eodhd.com the key and
// each security's symbol with the days wanted, and to the European Central Bank only a
// request for its published file. The key goes into the system's keychain and never comes
// back to the screen.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useEffect, useId, useRef, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import type {
  FetchProblem,
  FetchReport,
  FetchSettings,
  FetchSettingsView,
  PriceFetchPlan,
} from "../../engine";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";

export function FetchDrawer(props: {
  isOpen: boolean;
  onClose: () => void;
  /** Called once prices were fetched, with words to announce. */
  onDone: (text: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.isOpen}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide">{props.isOpen && <FetchLoader {...props} />}</Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function FetchLoader(props: { onClose: () => void; onDone: (text: string) => void }) {
  const engine = useEngine();
  const t = useT();
  const settings = useQuery({
    queryKey: keys.fetchSettings,
    queryFn: () => engine.fetchSettings(),
  });
  const plan = useQuery({ queryKey: keys.fetchPlan, queryFn: () => engine.priceFetchPlan() });
  const failed = settings.error ?? plan.error;
  if (failed || settings.data === null) {
    return (
      <>
        <Head t={t} onClose={props.onClose} />
        <div className="body">
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{failed ? describeError(t, failed) : t("error.fetch.unavailable")}</span>
          </div>
        </div>
      </>
    );
  }
  if (!settings.data || !plan.data) {
    // The heading is there from the start: the dialog takes its name from it as it opens.
    return (
      <>
        <Head t={t} onClose={props.onClose} />
        <p className="sr-only" role="status">
          {t("app.loading")}
        </p>
      </>
    );
  }
  return <FetchForm {...props} view={settings.data} plan={plan.data} />;
}

function Head(props: { t: Translate; onClose: () => void }) {
  return (
    <header>
      <Heading slot="title" level={2}>
        {props.t("fetch.title")}
      </Heading>
      <button
        type="button"
        className="btn btn-ghost btn-icon"
        aria-label={props.t("fetch.close")}
        onClick={props.onClose}
      >
        <Icon name="close" />
      </button>
    </header>
  );
}

/** What a fetch stored, in words. */
export function reportWords(t: Translate, report: FetchReport): string {
  return t("fetch.report", {
    prices: report.prices,
    rates: report.rates,
    day: formatDate(report.day, readerLocale()),
  });
}

/**
 * What went wrong with one security, one currency or one service, in words, led by what it
 * was about unless the words already say.
 */
function ProblemWords(props: { t: Translate; problem: FetchProblem }) {
  const { problem } = props;
  const words = describeError(props.t, {
    code: problem.code,
    message: problem.code,
    details: problem.details,
  });
  if (words.startsWith(problem.about)) {
    return <span>{words}</span>;
  }
  return (
    <span>
      <strong>{problem.about}</strong>: {words}
    </span>
  );
}

function FetchForm(props: {
  view: FetchSettingsView;
  plan: PriceFetchPlan;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const ids = {
    sent: useId(),
    key: useId(),
    keyTitle: useId(),
    last: useId(),
    off: useId(),
  };
  const { view, plan } = props;
  const settings = view.settings;
  const [problem, setProblem] = useState<unknown>(null);
  const [status, setStatus] = useState("");
  // Said to a screen reader only, where the screen already shows it: the button says it is
  // fetching, and the last fetch's report is set out below.
  const [spoken, setSpoken] = useState("");
  const [busy, setBusy] = useState(false);
  const [replacing, setReplacing] = useState(false);
  const [key, setKey] = useState("");
  const [shown, setShown] = useState(false);
  const [forgetting, setForgetting] = useState(false);
  // Where focus goes once the key's part of the drawer changes under it: to the field when one
  // opens, and to Replace once a key is saved, so a keyboard never loses its place.
  const keyField = useRef<HTMLInputElement>(null);
  const replaceButton = useRef<HTMLButtonElement>(null);
  const [focusNext, setFocusNext] = useState<"field" | "replace" | null>(null);
  useEffect(() => {
    // What focus goes to may come a moment later, with the settings the engine sends back.
    const field = !view.keySaved || replacing;
    const target =
      focusNext === "field" && field
        ? keyField.current
        : focusNext === "replace" && !field
          ? replaceButton.current
          : null;
    if (target) {
      target.focus();
      setFocusNext(null);
    }
  }, [focusNext, view.keySaved, replacing]);
  const keep = (next: FetchSettingsView) => queryClient.setQueryData(keys.fetchSettings, next);
  const rates = settings.rates && plan.rates.length > 0;

  async function change(patch: Partial<FetchSettings>) {
    setProblem(null);
    try {
      keep(await engine.saveFetchSettings({ ...settings, ...patch }));
      setSpoken("");
      setStatus(t("fetch.saved"));
    } catch (error) {
      setProblem(error);
    }
  }

  async function saveKey(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    try {
      const next = await engine.savePriceKey(key);
      keep(next);
      setKey("");
      setShown(false);
      setReplacing(false);
      setFocusNext("replace");
      setStatus(t("fetch.key.done", { store: next.keyStore }));
    } catch (error) {
      setProblem(error);
    }
  }

  async function forget() {
    setForgetting(false);
    setProblem(null);
    try {
      keep(await engine.forgetPriceKey());
      setFocusNext("field");
      setStatus(t("fetch.key.forgotten"));
    } catch (error) {
      setProblem(error);
    }
  }

  async function fetchNow() {
    setProblem(null);
    setBusy(true);
    setStatus("");
    setSpoken(t("fetch.fetching"));
    try {
      const report = await engine.fetchPrices();
      // The prices, the plan and the last fetch all change with it.
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const text = reportWords(t, report);
      setSpoken(text);
      props.onDone(text);
    } catch (error) {
      setSpoken("");
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <Head t={t} onClose={props.onClose} />
      <div className="body fetch-form">
        <p className="fetch-lead">{t("fetch.lead")}</p>
        <label className="check fetch-switch">
          <input
            type="checkbox"
            checked={settings.on}
            onChange={(event) => void change({ on: event.target.checked })}
          />
          <span>
            {t("fetch.on")}
            <span className="field-hint budget-hint">{t("fetch.on.hint")}</span>
          </span>
        </label>

        <section className="fetch-section" aria-labelledby={ids.sent}>
          <h3 id={ids.sent}>{t("fetch.sent.title")}</h3>
          {plan.securities.length > 0 ? (
            <>
              <p>{t("fetch.sent.eodhd")}</p>
              <table className="table">
                <caption className="sr-only">{t("fetch.sent.caption")}</caption>
                <thead>
                  <tr>
                    <th scope="col">{t("fetch.sent.symbol")}</th>
                    <th scope="col">{t("fetch.sent.security")}</th>
                    <th scope="col">{t("fetch.sent.days")}</th>
                  </tr>
                </thead>
                <tbody>
                  {plan.securities.map((security) => (
                    <tr key={security.security.id}>
                      <td>{security.symbol}</td>
                      <td>
                        {security.security.code}{" "}
                        <span className="muted">{security.security.name}</span>
                      </td>
                      <td>
                        {security.from === plan.today
                          ? formatDate(plan.today, locale)
                          : t("fetch.sent.span", {
                              from: formatDate(security.from, locale),
                              to: formatDate(plan.today, locale),
                            })}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          ) : (
            <p>{t("fetch.sent.noSecurities")}</p>
          )}
          {rates && (
            <p>
              {t("fetch.sent.ecb", {
                currencies: plan.rates.map((rate) => rate.currency.code).join(", "),
              })}
            </p>
          )}
          <p className="fetch-nothing-else">
            <Icon name="check" />
            <span>{t("fetch.sent.nothingElse")}</span>
          </p>
        </section>

        <section className="fetch-section" aria-labelledby={ids.keyTitle}>
          <h3 id={ids.keyTitle}>{t("fetch.key.title")}</h3>
          {view.keyProblem !== null && (
            <div className="banner banner-warning" role="alert">
              <Icon name="warning" />
              <span>{t("fetch.key.problem", { why: view.keyProblem })}</span>
            </div>
          )}
          {view.keySaved && !replacing ? (
            <div className="fetch-key">
              <span className="status status-positive">
                <Icon name="key" />
                {t("fetch.key.savedIn", { store: view.keyStore })}
              </span>
              <button
                ref={replaceButton}
                type="button"
                className="btn"
                onClick={() => {
                  setReplacing(true);
                  setFocusNext("field");
                }}
              >
                {t("fetch.key.replace")}
              </button>
              <button type="button" className="btn" onClick={() => setForgetting(true)}>
                {t("fetch.key.forget")}
              </button>
            </div>
          ) : (
            <form className="fetch-key-form" onSubmit={saveKey}>
              <div className="field">
                <label htmlFor={ids.key}>{t("fetch.key.label")}</label>
                <input
                  ref={keyField}
                  id={ids.key}
                  type={shown ? "text" : "password"}
                  autoComplete="off"
                  spellCheck={false}
                  aria-describedby={`${ids.key}-hint`}
                  value={key}
                  onChange={(event) => setKey(event.target.value)}
                />
                <span id={`${ids.key}-hint`} className="field-hint">
                  {t("fetch.key.hint", { store: view.keyStore })}
                </span>
              </div>
              <label className="check">
                <input
                  type="checkbox"
                  checked={shown}
                  onChange={(event) => setShown(event.target.checked)}
                />
                {t("fetch.key.show")}
              </label>
              <div className="fetch-key">
                <button type="submit" className="btn" disabled={key.trim() === ""}>
                  {t("fetch.key.save")}
                </button>
                {replacing && (
                  <button
                    type="button"
                    className="btn"
                    onClick={() => {
                      setReplacing(false);
                      setKey("");
                      setFocusNext("replace");
                    }}
                  >
                    {t("fetch.key.keep")}
                  </button>
                )}
              </div>
            </form>
          )}
        </section>

        <fieldset className="fetch-section fetch-choices">
          <legend>{t("fetch.choices")}</legend>
          <label className="check">
            <input
              type="checkbox"
              checked={settings.rates}
              onChange={(event) => void change({ rates: event.target.checked })}
            />
            <span>
              {t("fetch.rates")}
              <span className="field-hint budget-hint">{t("fetch.rates.hint")}</span>
            </span>
          </label>
          <label className="check">
            <input
              type="checkbox"
              checked={settings.onOpen}
              onChange={(event) => void change({ onOpen: event.target.checked })}
            />
            <span>
              {t("fetch.onOpen")}
              <span className="field-hint budget-hint">{t("fetch.onOpen.hint")}</span>
            </span>
          </label>
        </fieldset>

        {view.lastReport !== null && (
          <section className="fetch-section" aria-labelledby={ids.last}>
            <h3 id={ids.last}>{t("fetch.last.title")}</h3>
            <p>{reportWords(t, view.lastReport)}</p>
            {view.lastReport.problems.length > 0 && (
              <ul className="fetch-problems">
                {view.lastReport.problems.map((problem) => (
                  <li key={`${problem.about} ${problem.code}`}>
                    <Icon name="warning" />
                    <ProblemWords t={t} problem={problem} />
                  </li>
                ))}
              </ul>
            )}
          </section>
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
        <p className="sr-only" role="status">
          {spoken}
        </p>
      </div>
      <footer>
        <button
          type="button"
          className="btn btn-primary"
          disabled={busy || !settings.on}
          aria-describedby={settings.on ? undefined : ids.off}
          onClick={() => void fetchNow()}
        >
          <Icon name="refresh" />
          {busy ? t("fetch.fetching") : t("fetch.now")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("fetch.done")}
        </button>
        {!settings.on && (
          <span id={ids.off} className="field-hint">
            {t("fetch.now.off")}
          </span>
        )}
      </footer>
      <ConfirmDialog
        isOpen={forgetting}
        title={t("fetch.key.confirm.title")}
        body={t("fetch.key.confirm.body", { store: view.keyStore })}
        confirmLabel={t("fetch.key.forget")}
        cancelLabel={t("fetch.key.confirm.keep")}
        onConfirm={() => void forget()}
        onCancel={() => setForgetting(false)}
      />
    </>
  );
}
