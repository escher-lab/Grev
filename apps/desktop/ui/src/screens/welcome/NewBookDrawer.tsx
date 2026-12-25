// The form for a new book: its name, its currency, and the accounts it begins with. Where it is
// kept is chosen next, in the system's own folder picker.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type CSSProperties, type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { ChartChoice, NewBookRequest } from "../../engine";
import { readerLocale } from "../../format/amount";
import { currencyName, likelyCurrency } from "../../format/currency";
import { describeError, useT } from "../../i18n";

/** The charts the engine has words here for, and beginning with none. */
const BEGINNINGS = ["household", "business", "none"] as const;

export function NewBookDrawer({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const nameId = useId();
  const currencyId = useId();

  const [name, setName] = useState("");
  // Until the reader chooses, the currency is a guess from their locale.
  const [chosenCurrency, setChosenCurrency] = useState<string | null>(null);
  const [beginning, setBeginning] = useState<(typeof BEGINNINGS)[number]>("household");

  const currencies = useQuery({
    queryKey: keys.currencies,
    queryFn: () => engine.currencies(),
    enabled: isOpen,
  });
  const charts = useQuery({
    queryKey: keys.charts,
    queryFn: () => engine.charts(),
    enabled: isOpen,
  });
  const chart = charts.data?.find((one) => one.id === beginning);
  const choices = currencies.data ?? [];
  const currency = chosenCurrency ?? likelyCurrency(locale, choices);

  const create = useMutation({
    mutationFn: (request: NewBookRequest) => engine.createBook(request),
    onSuccess: (session) => {
      // No book means the reader closed the folder picker. Leave the form as it is.
      if (session.book !== null) {
        queryClient.setQueryData(keys.session, session);
        onClose();
      }
    },
  });

  function submit(event: FormEvent) {
    event.preventDefault();
    create.mutate({
      name: name.trim(),
      currency,
      ...(beginning === "none" ? {} : { chart: beginning }),
    });
  }

  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={isOpen}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer">
          <header>
            <Heading slot="title" level={2}>
              {t("newBook.title")}
            </Heading>
            <button
              type="button"
              className="btn btn-ghost btn-icon"
              aria-label={t("newBook.close")}
              onClick={onClose}
            >
              <Icon name="close" />
            </button>
          </header>

          <form id={formId} className="body" onSubmit={submit}>
            <div className="field">
              <label htmlFor={nameId}>{t("newBook.name")}</label>
              <input
                id={nameId}
                type="text"
                required
                // The reader has just opened this form, and its first field is where they
                // will type.
                autoFocus
                value={name}
                aria-describedby={`${nameId}-hint`}
                onChange={(event) => setName(event.target.value)}
              />
              <span id={`${nameId}-hint`} className="field-hint">
                {t("newBook.name.hint")}
              </span>
            </div>

            <div className="field">
              <label htmlFor={currencyId}>{t("newBook.currency")}</label>
              <select
                id={currencyId}
                value={currency}
                aria-describedby={`${currencyId}-hint`}
                onChange={(event) => setChosenCurrency(event.target.value)}
              >
                {choices.map((choice) => (
                  <option key={choice.code} value={choice.code}>
                    {choice.code} · {currencyName(locale, choice)}
                  </option>
                ))}
              </select>
              <span id={`${currencyId}-hint`} className="field-hint">
                {t("newBook.currency.hint")}
              </span>
            </div>

            <fieldset className="beginnings">
              <legend>{t("newBook.accounts")}</legend>
              {BEGINNINGS.map((one) => (
                <label key={one} className="check beginning">
                  <input
                    type="radio"
                    name="beginning"
                    value={one}
                    checked={one === beginning}
                    onChange={() => setBeginning(one)}
                  />
                  <span>
                    {t(`newBook.accounts.${one}` as const)}
                    <span className="field-hint">{t(`newBook.accounts.${one}.hint` as const)}</span>
                  </span>
                </label>
              ))}
              {chart && beginning !== "none" && <ChartList chart={chart} of={beginning} />}
            </fieldset>

            <p className="field-hint">{t("newBook.where")}</p>

            {create.isError && (
              <div className="banner banner-negative" role="alert">
                <Icon name="error" />
                <span>{describeError(t, create.error)}</span>
              </div>
            )}
          </form>

          <footer>
            <button
              type="submit"
              form={formId}
              className="btn btn-primary"
              disabled={create.isPending || choices.length === 0}
            >
              {t("newBook.create")}
            </button>
            <button type="button" className="btn" onClick={onClose}>
              {t("newBook.cancel")}
            </button>
          </footer>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/** The accounts a chart has, folded away until they are asked for. */
function ChartList({ chart, of }: { chart: ChartChoice; of: "household" | "business" }) {
  const t = useT();
  // Those that only group others are not counted, as on the Accounts screen.
  const count = chart.accounts.filter((account) => !account.placeholder).length;
  return (
    <details className="drawer-more">
      <summary>
        <span className="drawer-more-mark">
          <Icon name="chevron" />
        </span>
        {t(`newBook.accounts.${of}.list` as const, { count })}
      </summary>
      <div className="drawer-more-body">
        <ul className="chart-list">
          {chart.accounts.map((account, index) => (
            <li
              // Names repeat between groups, and the list never changes its order.
              // biome-ignore lint/suspicious/noArrayIndexKey: a fixed list, never sorted or cut.
              key={index}
              data-depth={account.depth}
              style={{ "--depth": account.depth } as CSSProperties}
            >
              {account.name}
            </li>
          ))}
        </ul>
        <p className="field-hint">{t("newBook.accounts.change")}</p>
      </div>
    </details>
  );
}
