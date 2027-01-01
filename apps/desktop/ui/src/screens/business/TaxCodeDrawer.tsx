// Adding a tax code, or changing one: the rates it adds up, in order, and how its tax behaves:
// whether it is offered on sales and purchases, whether tax on purchases is reclaimed, its
// e-invoice category, and what an invoice under it must say.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import { untilTheEnd } from "../../components/untilTheEnd";
import type { TaxCodeInput, TaxRateView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { listOf } from "../../format/entry";
import { type MessageId, useT } from "../../i18n";
import { SelectField, TextArea, TextField } from "./ContactDrawer";
import { DrawerHead, ProblemNote, SideDrawer } from "./parts";

export interface CodeDraft {
  id?: string;
  code: TaxCodeInput;
  deletable?: boolean;
}

export const BLANK_CODE: TaxCodeInput = {
  code: "",
  name: "",
  sales: true,
  purchases: true,
  recoverable: false,
  selfAssessed: false,
  category: "",
  exemptionCode: "",
  exemptionReason: "",
  discountLowers: false,
  notes: {},
  active: true,
  rates: [],
};

const CATEGORIES = ["", "S", "Z", "E", "AE", "K", "G", "O", "L", "M"];

export function TaxCodeDrawer(props: {
  draft: CodeDraft | null;
  rates: TaxRateView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.draft !== null} onClose={props.onClose}>
      {props.draft && <CodeForm {...props} draft={props.draft} />}
    </SideDrawer>
  );
}

function CodeForm(props: {
  draft: CodeDraft;
  rates: TaxRateView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const chooseId = useId();
  const [code, setCode] = useState<TaxCodeInput>(props.draft.code);
  const [adding, setAdding] = useState("");
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const change = (patch: Partial<TaxCodeInput>) => setCode((current) => ({ ...current, ...patch }));
  const editing = props.draft.id !== undefined;
  const rateOf = (id: string) => props.rates.find((rate) => rate.id === id);
  // A fixed amount from GnuCash cannot be charged again, so nothing new can add it up.
  const addable = props.rates.filter((rate) => !rate.fixed && !code.rates.includes(rate.id));
  const fixed = props.rates.filter((rate) => rate.fixed && code.rates.includes(rate.id));

  function move(index: number, by: number) {
    const rates = [...code.rates];
    const [moved] = rates.splice(index, 1);
    if (moved === undefined) {
      return;
    }
    rates.splice(index + by, 0, moved);
    change({ rates });
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    try {
      await engine.dispatch({ type: "saveTaxCode", id: props.draft.id, code });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("tax.saved", { code: code.code.trim() }));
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
      await engine.dispatch({ type: "deleteTaxCode", id: props.draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("tax.deleted", { code: props.draft.code.code }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    }
  }

  const check = (label: MessageId, checked: boolean, onChange: (checked: boolean) => void) => (
    <label className="check">
      <input
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span>{t(label)}</span>
    </label>
  );

  return (
    <>
      <DrawerHead
        title={
          editing
            ? t("taxCode.title.edit", { code: props.draft.code.code })
            : t("taxCode.title.new")
        }
        onClose={props.onClose}
      />
      <form id={formId} className="body" onSubmit={save}>
        <TextField
          label={t("taxCode.code")}
          value={code.code}
          onChange={(value) => change({ code: value })}
          hint={t("taxCode.code.hint")}
          required
          autoFocus
        />
        <TextField
          label={t("taxCode.name")}
          value={code.name}
          onChange={(name) => change({ name })}
        />
        <section className="tax-code-rates" aria-labelledby={`${formId}-rates`}>
          <h3 id={`${formId}-rates`}>{t("taxCode.rates")}</h3>
          {code.rates.length === 0 ? (
            <p className="muted">{t("taxCode.rates.none")}</p>
          ) : (
            <ol className="tax-code-parts">
              {code.rates.map((id, index) => {
                const rate = rateOf(id);
                const name = rate ? rate.rate.code : id;
                return (
                  <li key={id}>
                    <span className="grow">
                      {name}
                      {rate && <span className="muted"> · {rate.rate.name}</span>}
                    </span>
                    <button
                      type="button"
                      className="btn btn-icon"
                      aria-label={t("taxCode.rates.up", { code: name })}
                      title={t("taxCode.rates.up", { code: name })}
                      {...untilTheEnd(index === 0, () => move(index, -1))}
                    >
                      <Icon name="arrowUp" />
                    </button>
                    <button
                      type="button"
                      className="btn btn-icon"
                      aria-label={t("taxCode.rates.down", { code: name })}
                      title={t("taxCode.rates.down", { code: name })}
                      {...untilTheEnd(index === code.rates.length - 1, () => move(index, 1))}
                    >
                      <Icon name="arrowDown" />
                    </button>
                    <button
                      type="button"
                      className="btn btn-icon"
                      aria-label={t("taxCode.rates.remove", { code: name })}
                      title={t("taxCode.rates.remove", { code: name })}
                      onClick={() => change({ rates: code.rates.filter((other) => other !== id) })}
                    >
                      <Icon name="close" />
                    </button>
                  </li>
                );
              })}
            </ol>
          )}
          {fixed.length > 0 && (
            <p>
              {t("taxCode.fixed", {
                count: fixed.length,
                rates: listOf(
                  fixed.map((rate) => rate.rate.code),
                  readerLocale(),
                ),
              })}
            </p>
          )}
          {addable.length > 0 && (
            <div className="find-symbol-row">
              <div className="field">
                <label htmlFor={chooseId}>{t("taxCode.rates.choose")}</label>
                <select
                  id={chooseId}
                  value={adding}
                  onChange={(event) => setAdding(event.target.value)}
                >
                  <option value="" />
                  {addable.map((rate) => (
                    <option key={rate.id} value={rate.id}>
                      {rate.rate.code} · {rate.rate.name}
                    </option>
                  ))}
                </select>
              </div>
              <button
                type="button"
                className="btn"
                disabled={adding === ""}
                onClick={() => {
                  change({ rates: [...code.rates, adding] });
                  setAdding("");
                }}
              >
                <Icon name="plus" />
                {t("taxCode.rates.add")}
              </button>
            </div>
          )}
        </section>
        {check("taxCode.sales", code.sales, (sales) => change({ sales }))}
        {check("taxCode.purchases", code.purchases, (purchases) => change({ purchases }))}
        {check("taxCode.recoverable", code.recoverable, (recoverable) => change({ recoverable }))}
        {check("taxCode.selfAssessed", code.selfAssessed, (selfAssessed) =>
          change({ selfAssessed }),
        )}
        {check("taxCode.discountLowers", code.discountLowers, (discountLowers) =>
          change({ discountLowers }),
        )}
        <SelectField
          label={t("taxCode.category")}
          value={code.category}
          onChange={(category) => change({ category })}
        >
          {CATEGORIES.map((category) => (
            <option key={category} value={category}>
              {t(`taxCategory.${category || "none"}` as MessageId)}
            </option>
          ))}
        </SelectField>
        <TextField
          label={t("taxCode.exemptionCode")}
          value={code.exemptionCode}
          onChange={(exemptionCode) => change({ exemptionCode })}
          hint={t("taxCode.exemptionCode.hint")}
        />
        <TextField
          label={t("taxCode.exemptionReason")}
          value={code.exemptionReason}
          onChange={(exemptionReason) => change({ exemptionReason })}
        />
        <h3>{t("taxCode.notes")}</h3>
        <TextArea
          label={t("taxCode.notes.en")}
          value={code.notes.en ?? ""}
          onChange={(en) => change({ notes: { ...code.notes, en } })}
        />
        <TextArea
          label={t("taxCode.notes.de")}
          value={code.notes.de ?? ""}
          onChange={(de) => change({ notes: { ...code.notes, de } })}
        />
        {check("taxCode.active", code.active, (active) => change({ active }))}
        {editing && !props.draft.deletable && <p className="field-hint">{t("taxCode.inUse")}</p>}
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
        title={t("taxCode.confirm.title", { code: props.draft.code.code })}
        body={t("taxCode.confirm.body")}
        confirmLabel={t("business.delete")}
        cancelLabel={t("business.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setConfirming(false)}
      />
    </>
  );
}
