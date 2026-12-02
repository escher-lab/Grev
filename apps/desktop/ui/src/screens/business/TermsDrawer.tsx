// Adding terms of payment, or changing some: so many days after a document's date, or a day
// of the next month with a cutoff, and an early-payment discount where there is one.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import type { TermsInput, TermsKindView } from "../../engine";
import { useT } from "../../i18n";
import { TextField } from "./ContactDrawer";
import { DrawerHead, ProblemNote, SideDrawer } from "./parts";

export interface TermsDraft {
  id?: string;
  terms: TermsInput;
  deletable?: boolean;
}

export const BLANK_TERMS: TermsInput = {
  name: "",
  kind: "days",
  due: 30,
  cutoff: 0,
  discountDays: 0,
  discount: "",
  active: true,
};

export function TermsDrawer(props: {
  draft: TermsDraft | null;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.draft !== null} onClose={props.onClose}>
      {props.draft && <TermsForm {...props} draft={props.draft} />}
    </SideDrawer>
  );
}

/** A whole number as typed; anything else is nought. */
function whole(text: string): number {
  const number = Number.parseInt(text, 10);
  return Number.isFinite(number) ? number : 0;
}

function TermsForm(props: {
  draft: TermsDraft;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const kindName = useId();
  const [terms, setTerms] = useState<TermsInput>(props.draft.terms);
  // Figures are held as typed, so a field can be emptied while it is changed.
  const [due, setDue] = useState(String(props.draft.terms.due));
  const [cutoff, setCutoff] = useState(String(props.draft.terms.cutoff));
  const [discountDays, setDiscountDays] = useState(
    props.draft.terms.discountDays === 0 ? "" : String(props.draft.terms.discountDays),
  );
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const change = (patch: Partial<TermsInput>) => setTerms((current) => ({ ...current, ...patch }));
  const editing = props.draft.id !== undefined;
  const nextMonth = terms.kind === "next_month";

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    const discounted = terms.discount.trim() !== "" && Number(terms.discount) !== 0;
    try {
      await engine.dispatch({
        type: "saveTerms",
        id: props.draft.id,
        terms: {
          ...terms,
          due: whole(due),
          cutoff: nextMonth ? whole(cutoff) : 0,
          discountDays: discounted ? whole(discountDays) : 0,
          discount: discounted ? terms.discount : "",
        },
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("terms.saved", { name: terms.name.trim() }));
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
      await engine.dispatch({ type: "deleteTerms", id: props.draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("terms.deleted", { name: props.draft.terms.name }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    }
  }

  const kindChoice = (kind: TermsKindView, label: string) => (
    <label className="check">
      <input
        type="radio"
        name={kindName}
        checked={terms.kind === kind}
        onChange={() => change({ kind })}
      />
      <span>{label}</span>
    </label>
  );

  return (
    <>
      <DrawerHead
        title={
          editing ? t("terms.title.edit", { name: props.draft.terms.name }) : t("terms.title.new")
        }
        onClose={props.onClose}
      />
      <form id={formId} className="body" onSubmit={save}>
        <TextField
          label={t("terms.name")}
          value={terms.name}
          onChange={(name) => change({ name })}
          hint={t("terms.name.hint")}
          required
          autoFocus
        />
        <fieldset className="contact-roles">
          <legend>{t("terms.kind")}</legend>
          {kindChoice("days", t("terms.kind.days"))}
          {kindChoice("next_month", t("terms.kind.next_month"))}
        </fieldset>
        <div className="trade-row">
          <TextField
            label={nextMonth ? t("terms.due.day") : t("terms.due.days")}
            value={due}
            onChange={setDue}
            inputMode="numeric"
          />
          {nextMonth && (
            <TextField
              label={t("terms.cutoff")}
              value={cutoff}
              onChange={setCutoff}
              hint={t("terms.cutoff.hint")}
            />
          )}
        </div>
        <div className="trade-row">
          <TextField
            label={t("terms.discount")}
            value={terms.discount}
            onChange={(discount) => change({ discount })}
            inputMode="decimal"
          />
          <TextField
            label={nextMonth ? t("terms.discountDays.day") : t("terms.discountDays.days")}
            value={discountDays}
            onChange={setDiscountDays}
            inputMode="numeric"
          />
        </div>
        <label className="check">
          <input
            type="checkbox"
            checked={terms.active}
            onChange={(event) => change({ active: event.target.checked })}
          />
          <span>{t("terms.active")}</span>
        </label>
        {editing && !props.draft.deletable && <p className="field-hint">{t("terms.inUse")}</p>}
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
        title={t("terms.confirm.title", { name: props.draft.terms.name })}
        body={t("terms.confirm.body")}
        confirmLabel={t("business.delete")}
        cancelLabel={t("business.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setConfirming(false)}
      />
    </>
  );
}
