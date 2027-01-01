// Adding a tax rate, or changing one: its code and name, the accounts its tax is kept in, and
// what it is from each day. A rate no code adds up can be deleted.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import type { TaxRateInput, TaxRateValueInput } from "../../engine";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { useT } from "../../i18n";
import { TextField } from "./ContactDrawer";
import { AccountField, DrawerHead, ProblemNote, SideDrawer, useAccountPath } from "./parts";

export interface RateDraft {
  id?: string;
  rate: TaxRateInput;
  deletable?: boolean;
  /** Whether it is a fixed amount from GnuCash, which has no rate to give. */
  fixed?: boolean;
}

export const BLANK_RATE: TaxRateInput = {
  code: "",
  name: "",
  salesAccount: "",
  purchasesAccount: "",
  active: true,
  values: [{ from: "", rate: "", source: "" }],
};

export function TaxRateDrawer(props: {
  draft: RateDraft | null;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.draft !== null} onClose={props.onClose} wide>
      {props.draft && <RateForm {...props} draft={props.draft} />}
    </SideDrawer>
  );
}

function RateForm(props: {
  draft: RateDraft;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const pathOf = useAccountPath();
  const [rate, setRate] = useState<TaxRateInput>(() => ({
    ...props.draft.rate,
    salesAccount: pathOf(props.draft.rate.salesAccount),
    purchasesAccount: pathOf(props.draft.rate.purchasesAccount),
  }));
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const change = (patch: Partial<TaxRateInput>) => setRate((current) => ({ ...current, ...patch }));
  const editing = props.draft.id !== undefined;

  function changeValue(index: number, patch: Partial<TaxRateValueInput>) {
    change({
      values: rate.values.map((value, at) =>
        at === index
          ? {
              ...value,
              ...patch,
              source: patch.rate !== undefined || patch.from !== undefined ? "" : value.source,
            }
          : value,
      ),
    });
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    try {
      await engine.dispatch({
        type: "saveTaxRate",
        id: props.draft.id,
        rate: {
          ...rate,
          values: rate.values.filter((value) => value.from !== "" || value.rate !== ""),
        },
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("tax.saved", { code: rate.code.trim() }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    if (!props.draft.id) {
      return;
    }
    setConfirming(false);
    try {
      await engine.dispatch({ type: "deleteTaxRate", id: props.draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("tax.deleted", { code: props.draft.rate.code }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    }
  }

  return (
    <>
      <DrawerHead
        title={
          editing
            ? t("taxRate.title.edit", { code: props.draft.rate.code })
            : t("taxRate.title.new")
        }
        onClose={props.onClose}
      />
      <form id={formId} className="body" onSubmit={save}>
        <div className="trade-row">
          <TextField
            label={t("taxRate.code")}
            value={rate.code}
            onChange={(code) => change({ code })}
            hint={t("taxRate.code.hint")}
            required
            autoFocus
          />
          <TextField
            label={t("taxRate.name")}
            value={rate.name}
            onChange={(name) => change({ name })}
          />
        </div>
        <AccountField
          label={t("taxRate.salesAccount")}
          value={rate.salesAccount}
          onChange={(salesAccount) => change({ salesAccount })}
          kinds={["liability"]}
          example="Liabilities:Sales tax payable"
        />
        <AccountField
          label={t("taxRate.purchasesAccount")}
          value={rate.purchasesAccount}
          onChange={(purchasesAccount) => change({ purchasesAccount })}
          kinds={["asset", "liability"]}
          example="Assets:Input VAT"
        />
        {props.draft.fixed ? (
          <p>{t("taxRate.fixed")}</p>
        ) : (
          <section aria-labelledby={`${formId}-values`}>
            <h3 id={`${formId}-values`}>{t("taxRate.values")}</h3>
            <table className="table tax-rate-values">
              <caption className="sr-only">{t("taxRate.values.caption")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("taxRate.values.from")}</th>
                  <th scope="col" className="num">
                    {t("taxRate.values.rate")}
                  </th>
                  <th scope="col">{t("taxRate.values.source")}</th>
                  <th scope="col">
                    <span className="sr-only">{t("contacts.column.actions")}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {rate.values.map((value, index) => (
                  <tr key={value.id ?? `new-${index}`}>
                    <td>
                      <input
                        type="date"
                        aria-label={t("taxRate.values.from")}
                        value={value.from}
                        onChange={(event) => changeValue(index, { from: event.target.value })}
                      />
                    </td>
                    <td className="num">
                      <input
                        type="text"
                        inputMode="decimal"
                        className="num tax-rate-percent"
                        aria-label={t("taxRate.values.rate")}
                        value={value.rate}
                        onChange={(event) => changeValue(index, { rate: event.target.value })}
                      />
                    </td>
                    <td className="tax-rate-source">{value.source || t("taxRate.values.typed")}</td>
                    <td>
                      <button
                        type="button"
                        className="btn btn-icon"
                        aria-label={t("taxRate.values.remove", {
                          date: value.from ? formatDate(value.from, locale) : "",
                        })}
                        title={t("taxRate.values.remove", {
                          date: value.from ? formatDate(value.from, locale) : "",
                        })}
                        onClick={() =>
                          change({ values: rate.values.filter((_, at) => at !== index) })
                        }
                      >
                        <Icon name="close" />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            <button
              type="button"
              className="btn"
              onClick={() =>
                change({ values: [...rate.values, { from: "", rate: "", source: "" }] })
              }
            >
              <Icon name="plus" />
              {t("taxRate.values.add")}
            </button>
          </section>
        )}
        <label className="check">
          <input
            type="checkbox"
            checked={rate.active}
            onChange={(event) => change({ active: event.target.checked })}
          />
          <span>{t("taxRate.active")}</span>
        </label>
        {editing && !props.draft.deletable && <p className="field-hint">{t("taxRate.inUse")}</p>}
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("business.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
        {editing && props.draft.deletable && (
          <button type="button" className="btn btn-danger" onClick={() => setConfirming(true)}>
            {t("business.delete")}
          </button>
        )}
      </footer>
      <ConfirmDialog
        isOpen={confirming}
        title={t("taxRate.confirm.title", { code: props.draft.rate.code })}
        body={t("taxRate.confirm.body")}
        confirmLabel={t("business.delete")}
        cancelLabel={t("business.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setConfirming(false)}
      />
    </>
  );
}
