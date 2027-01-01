// How the book works out the cost of shares sold, the tax rules it follows, and what each
// account holding a security does differently: its own way of working out cost, and whether
// it is taxed. Also which income accounts receive realized gains. One save is one change,
// which one undo takes back.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { WithPath } from "../../components/Words";
import type {
  AccountInvestingInput,
  AccountInvestingView,
  AccountTax,
  AccountView,
  CostBasis,
  InvestmentSettingsView,
  TaxRules,
} from "../../engine";
import { describeError, type MessageId, type Translate, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";

const METHODS: CostBasis[] = ["fifo", "lifo", "average", "chosen"];
const TAXES: AccountTax[] = ["taxable", "deferred", "exempt"];

export function SettingsDrawer(props: {
  isOpen: boolean;
  onClose: () => void;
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
        <Dialog className="drawer drawer-widest">
          {props.isOpen && <SettingsLoader {...props} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function SettingsLoader(props: { onClose: () => void; onDone: (text: string) => void }) {
  const engine = useEngine();
  const t = useT();
  const settings = useQuery({
    queryKey: keys.investmentSettings,
    queryFn: () => engine.investmentSettings(),
  });
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  if (settings.isError || accounts.isError) {
    return (
      <>
        <Head t={t} onClose={props.onClose} />
        <div className="body">
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, settings.error ?? accounts.error)}</span>
          </div>
        </div>
      </>
    );
  }
  if (!settings.data || !accounts.data) {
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
  return <SettingsForm {...props} view={settings.data} accounts={accounts.data.accounts} />;
}

function Head(props: { t: Translate; onClose: () => void }) {
  return (
    <header>
      <Heading slot="title" level={2}>
        {props.t("settings.title")}
      </Heading>
      <button
        type="button"
        className="btn btn-ghost btn-icon"
        aria-label={props.t("settings.close")}
        onClick={props.onClose}
      >
        <Icon name="close" />
      </button>
    </header>
  );
}

/** An account's settings as the form holds them. */
interface AccountFields {
  costBasis: CostBasis | "book";
  tax: AccountTax;
  gains: boolean;
}

function fieldsOf(setting: AccountInvestingView | undefined): AccountFields {
  return {
    costBasis: setting?.costBasis ?? "book",
    tax: setting?.tax ?? "taxable",
    gains: setting?.role === "gains",
  };
}

function SettingsForm(props: {
  view: InvestmentSettingsView;
  accounts: readonly AccountView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const ids = { method: useId(), rules: useId(), gains: useId() };
  const { view } = props;
  const [method, setMethod] = useState<CostBasis>(view.costBasis);
  const [rules, setRules] = useState<TaxRules>(view.taxRules);
  const holders = view.accounts.filter((setting) => setting.account.commodity.kind !== "currency");
  // One that gains go to already is listed though it has been closed, so that it can be unticked.
  const incomes = offeredAccounts(props.accounts, {
    kinds: ["income"],
    chosen: view.accounts
      .filter((setting) => setting.role === "gains")
      .map((setting) => setting.account.id),
  });
  const settingOf = (id: string) => view.accounts.find((setting) => setting.account.id === id);
  const [fields, setFields] = useState<Record<string, AccountFields>>(() =>
    Object.fromEntries(
      [...holders.map((setting) => setting.account.id), ...incomes.map((income) => income.id)].map(
        (id) => [id, fieldsOf(settingOf(id))],
      ),
    ),
  );
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const change = (id: string, patch: Partial<AccountFields>) =>
    setFields((current) => ({
      ...current,
      [id]: { ...(current[id] ?? fieldsOf(undefined)), ...patch },
    }));

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    // Only the accounts whose settings change are sent.
    const accounts: AccountInvestingInput[] = [];
    for (const [id, wanted] of Object.entries(fields)) {
      const had = fieldsOf(settingOf(id));
      if (
        had.costBasis === wanted.costBasis &&
        had.tax === wanted.tax &&
        had.gains === wanted.gains
      ) {
        continue;
      }
      accounts.push({
        account: id,
        ...(wanted.costBasis === "book" ? {} : { costBasis: wanted.costBasis }),
        tax: wanted.tax,
        role: wanted.gains ? "gains" : "none",
      });
    }
    setBusy(true);
    try {
      await engine.dispatch({
        type: "setInvestmentSettings",
        costBasis: method,
        taxRules: rules,
        accounts,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("settings.saved"));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <Head t={t} onClose={props.onClose} />
      <form id={formId} className="body settings-form" onSubmit={save}>
        <div className="trade-row">
          <div className="field">
            <label htmlFor={ids.method}>{t("settings.method")}</label>
            <select
              id={ids.method}
              value={method}
              onChange={(event) => setMethod(event.target.value as CostBasis)}
            >
              {METHODS.map((option) => (
                <option key={option} value={option}>
                  {t(`settings.method.${option}` as MessageId)}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label htmlFor={ids.rules}>{t("settings.taxRules")}</label>
            <select
              id={ids.rules}
              value={rules}
              aria-describedby={`${ids.rules}-hint`}
              onChange={(event) => setRules(event.target.value as TaxRules)}
            >
              <option value="none">{t("settings.taxRules.none")}</option>
              <option value="us">{t("settings.taxRules.us")}</option>
            </select>
            <span id={`${ids.rules}-hint`} className="field-hint">
              {t("settings.taxRules.hint")}
            </span>
          </div>
        </div>

        {holders.length > 0 && (
          <section>
            <h3>{t("settings.accounts")}</h3>
            <div className="table-scroll-narrow">
              <table className="table settings-accounts">
                <caption className="sr-only">{t("settings.accounts.caption")}</caption>
                <thead>
                  <tr>
                    <th scope="col">{t("settings.account")}</th>
                    <th scope="col">{t("settings.accountMethod")}</th>
                    <th scope="col">{t("settings.tax")}</th>
                  </tr>
                </thead>
                <tbody>
                  {holders.map((setting) => {
                    const id = setting.account.id;
                    const current = fields[id] ?? fieldsOf(setting);
                    return (
                      <tr key={id}>
                        <th scope="row" className="row-name">
                          <WithPath text={setting.account.path} />
                        </th>
                        <td>
                          <select
                            aria-label={t("settings.methodOf", { account: setting.account.path })}
                            value={current.costBasis}
                            onChange={(event) =>
                              change(id, { costBasis: event.target.value as CostBasis | "book" })
                            }
                          >
                            <option value="book">{t("settings.method.book")}</option>
                            {METHODS.map((option) => (
                              <option key={option} value={option}>
                                {t(`settings.method.${option}` as MessageId)}
                              </option>
                            ))}
                          </select>
                        </td>
                        <td>
                          <select
                            aria-label={t("settings.taxOf", { account: setting.account.path })}
                            value={current.tax}
                            onChange={(event) =>
                              change(id, { tax: event.target.value as AccountTax })
                            }
                          >
                            {TAXES.map((option) => (
                              <option key={option} value={option}>
                                {t(`settings.tax.${option}` as MessageId)}
                              </option>
                            ))}
                          </select>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </section>
        )}

        {incomes.length > 0 && (
          <fieldset className="settings-gains" aria-describedby={`${ids.gains}-hint`}>
            <legend>{t("settings.gains")}</legend>
            <p id={`${ids.gains}-hint`} className="field-hint">
              {t("settings.gains.hint")}
            </p>
            {incomes.map((income) => (
              <label key={income.id} className="check">
                <input
                  type="checkbox"
                  checked={fields[income.id]?.gains ?? false}
                  onChange={(event) => change(income.id, { gains: event.target.checked })}
                />
                {income.path}
              </label>
            ))}
          </fieldset>
        )}

        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("settings.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("settings.cancel")}
        </button>
      </footer>
    </>
  );
}
