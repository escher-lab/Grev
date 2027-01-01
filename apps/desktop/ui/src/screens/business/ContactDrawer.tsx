// Adding a contact, or changing one: who they are and what they are to the business, how to
// reach them, their address, their tax, how they are invoiced and paid, and the accounts
// their lines go to. A contact nothing names can be deleted; any other can be made inactive.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import type { ContactInput, DocumentFormat, NextNumbers } from "../../engine";
import { type MessageId, useT } from "../../i18n";
import { AddressFields } from "./AddressFields";
import { AccountField, DrawerHead, ProblemNote, SideDrawer, useAccountPath } from "./parts";

/** A contact as the drawer holds it. */
export interface ContactDraft {
  /** The contact being changed; absent for a new one. */
  id?: string;
  contact: ContactInput;
  /** Whether nothing names it, so it can be deleted. */
  deletable?: boolean;
}

export const BLANK_CONTACT: ContactInput = {
  name: "",
  customer: true,
  supplier: false,
  employee: false,
  customerNumber: "",
  supplierNumber: "",
  employeeNumber: "",
  contact: "",
  email: "",
  phone: "",
  address: { lines: "", postcode: "", city: "", region: "", country: "" },
  delivery: { lines: "", postcode: "", city: "", region: "", country: "" },
  vatId: "",
  taxNumber: "",
  registration: "",
  endpointScheme: "",
  endpointId: "",
  buyerReference: "",
  iban: "",
  bic: "",
  currency: "",
  terms: "",
  taxCode: "",
  exemptReason: "",
  exemptCertificate: "",
  exemptUntil: "",
  incomeAccount: "",
  expenseAccount: "",
  cardAccount: "",
  pricesIncludeTax: false,
  discount: "",
  creditLimit: "",
  language: "",
  documentFormat: "pdf",
  notes: "",
  active: true,
};

const FORMATS: DocumentFormat[] = ["pdf", "factur_x", "xrechnung"];

export function ContactDrawer(props: {
  draft: ContactDraft | null;
  next: NextNumbers;
  onClose: () => void;
  onDone: (text: string) => void;
  /** Hears that the contact is being deleted, or is to stay after all. */
  onDeleting?: (deleting: boolean) => void;
  /** Hears of it in place of `onDone` once the contact is deleted, and the page with it. */
  onDeleted?: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.draft !== null} onClose={props.onClose} wide>
      {props.draft && <ContactForm {...props} draft={props.draft} />}
    </SideDrawer>
  );
}

function ContactForm(props: {
  draft: ContactDraft;
  next: NextNumbers;
  onClose: () => void;
  onDone: (text: string) => void;
  onDeleting?: (deleting: boolean) => void;
  onDeleted?: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const pathOf = useAccountPath();
  const terms = useQuery({ queryKey: keys.terms, queryFn: () => engine.terms() });
  const codes = useQuery({ queryKey: keys.taxCodes(""), queryFn: () => engine.taxCodes({}) });
  const packs = useQuery({ queryKey: keys.taxPacks, queryFn: () => engine.taxPacks() });
  const [contact, setContact] = useState<ContactInput>(() => ({
    ...props.draft.contact,
    // Accounts are named by their paths here; the engine takes either.
    incomeAccount: pathOf(props.draft.contact.incomeAccount),
    expenseAccount: pathOf(props.draft.contact.expenseAccount),
    cardAccount: pathOf(props.draft.contact.cardAccount),
  }));
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const change = (patch: Partial<ContactInput>) =>
    setContact((current) => ({ ...current, ...patch }));
  const editing = props.draft.id !== undefined;
  const exemptions = packs.data?.packs.find((pack) => pack.id === "us")?.exemptions ?? [];

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    try {
      await engine.dispatch(
        props.draft.id
          ? { type: "editContact", id: props.draft.id, contact }
          : { type: "createContact", ...contact },
      );
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("contacts.saved", { name: contact.name.trim() }));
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
    props.onDeleting?.(true);
    try {
      await engine.dispatch({ type: "deleteContact", id: props.draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onClose();
      (props.onDeleted ?? props.onDone)(t("contacts.deleted", { name: props.draft.contact.name }));
    } catch (error) {
      props.onDeleting?.(false);
      setProblem(error);
    }
  }

  return (
    <>
      <DrawerHead
        title={
          editing
            ? t("contact.title.edit", { name: props.draft.contact.name })
            : t("contact.title.new")
        }
        onClose={props.onClose}
      />
      <form id={formId} className="body" onSubmit={save}>
        <h3>{t("contact.section.who")}</h3>
        <TextField
          label={t("contact.name")}
          value={contact.name}
          onChange={(name) => change({ name })}
          required
          autoFocus
        />
        <fieldset className="contact-roles">
          <legend>{t("contact.roles")}</legend>
          <RoleCheck
            label={t("contact.customer")}
            checked={contact.customer}
            onChange={(customer) => change({ customer })}
          />
          <RoleCheck
            label={t("contact.supplier")}
            checked={contact.supplier}
            onChange={(supplier) => change({ supplier })}
          />
          <RoleCheck
            label={t("contact.employee")}
            checked={contact.employee}
            onChange={(employee) => change({ employee })}
          />
        </fieldset>
        {contact.customer && (
          <TextField
            label={t("contact.customerNumber")}
            value={contact.customerNumber}
            onChange={(customerNumber) => change({ customerNumber })}
            hint={numberHint(t, props.next.customer)}
          />
        )}
        {contact.supplier && (
          <TextField
            label={t("contact.supplierNumber")}
            value={contact.supplierNumber}
            onChange={(supplierNumber) => change({ supplierNumber })}
            hint={numberHint(t, props.next.supplier)}
          />
        )}
        {contact.employee && (
          <TextField
            label={t("contact.employeeNumber")}
            value={contact.employeeNumber}
            onChange={(employeeNumber) => change({ employeeNumber })}
            hint={numberHint(t, props.next.employee)}
          />
        )}

        <h3>{t("contact.section.reach")}</h3>
        <TextField
          label={t("contact.person")}
          value={contact.contact}
          onChange={(value) => change({ contact: value })}
        />
        <TextField
          label={t("contact.email")}
          value={contact.email}
          onChange={(email) => change({ email })}
          type="email"
        />
        <TextField
          label={t("contact.phone")}
          value={contact.phone}
          onChange={(phone) => change({ phone })}
          type="tel"
        />

        <h3>{t("contact.section.address")}</h3>
        <AddressFields value={contact.address} onChange={(address) => change({ address })} />
        <h3>{t("contact.section.delivery")}</h3>
        <AddressFields value={contact.delivery} onChange={(delivery) => change({ delivery })} />

        <h3>{t("contact.section.tax")}</h3>
        <TextField
          label={t("contact.vatId")}
          value={contact.vatId}
          onChange={(vatId) => change({ vatId })}
        />
        <TextField
          label={t("contact.taxNumber")}
          value={contact.taxNumber}
          onChange={(taxNumber) => change({ taxNumber })}
        />
        <TextField
          label={t("contact.registration")}
          value={contact.registration}
          onChange={(registration) => change({ registration })}
        />
        <SelectField
          label={t("contact.taxCode")}
          value={contact.taxCode}
          onChange={(taxCode) => change({ taxCode })}
        >
          <option value="">{t("contact.taxCode.none")}</option>
          {(codes.data?.codes ?? [])
            .filter((code) => (code.code.active && !code.fixed) || code.id === contact.taxCode)
            .map((code) => (
              <option key={code.id} value={code.id}>
                {code.code.code} · {code.code.name}
              </option>
            ))}
        </SelectField>
        {contact.customer && exemptions.length > 0 && (
          <>
            <SelectField
              label={t("contact.exemptReason")}
              value={contact.exemptReason}
              onChange={(exemptReason) => change({ exemptReason })}
            >
              <option value="">{t("contact.exempt.none")}</option>
              {exemptions.map((exemption) => (
                <option key={exemption.code} value={exemption.code}>
                  {exemption.name}
                </option>
              ))}
            </SelectField>
            {contact.exemptReason !== "" && (
              <div className="trade-row">
                <TextField
                  label={t("contact.exemptCertificate")}
                  value={contact.exemptCertificate}
                  onChange={(exemptCertificate) => change({ exemptCertificate })}
                />
                <TextField
                  label={t("contact.exemptUntil")}
                  value={contact.exemptUntil}
                  onChange={(exemptUntil) => change({ exemptUntil })}
                  type="date"
                />
              </div>
            )}
          </>
        )}
        <label className="check">
          <input
            type="checkbox"
            checked={contact.pricesIncludeTax}
            onChange={(event) => change({ pricesIncludeTax: event.target.checked })}
          />
          <span>{t("contact.pricesIncludeTax")}</span>
        </label>

        <h3>{t("contact.section.invoicing")}</h3>
        <div className="trade-row">
          <TextField
            label={t("contact.currency")}
            value={contact.currency}
            onChange={(currency) => change({ currency: currency.toUpperCase() })}
            hint={t("contact.currency.hint")}
            maxLength={3}
          />
          <SelectField
            label={t("contact.terms")}
            value={contact.terms}
            onChange={(value) => change({ terms: value })}
          >
            <option value="">{t("contact.terms.business")}</option>
            {(terms.data?.terms ?? [])
              .filter((one) => one.terms.active || one.id === contact.terms)
              .map((one) => (
                <option key={one.id} value={one.id}>
                  {one.terms.name}
                </option>
              ))}
          </SelectField>
        </div>
        <div className="trade-row">
          <TextField
            label={t("contact.discount")}
            value={contact.discount}
            onChange={(discount) => change({ discount })}
            inputMode="decimal"
          />
          <TextField
            label={t("contact.creditLimit")}
            value={contact.creditLimit}
            onChange={(creditLimit) => change({ creditLimit })}
            inputMode="decimal"
          />
        </div>
        <div className="trade-row">
          <SelectField
            label={t("contact.language")}
            value={contact.language}
            onChange={(language) => change({ language })}
          >
            <option value="">{t("contact.language.business")}</option>
            <option value="en">{t("language.en")}</option>
            <option value="de">{t("language.de")}</option>
          </SelectField>
          <SelectField
            label={t("contact.format")}
            value={contact.documentFormat}
            onChange={(format) => change({ documentFormat: format as DocumentFormat })}
          >
            {FORMATS.map((format) => (
              <option key={format} value={format}>
                {t(`contact.format.${format}` as MessageId)}
              </option>
            ))}
          </SelectField>
        </div>
        <TextField
          label={t("contact.buyerReference")}
          value={contact.buyerReference}
          onChange={(buyerReference) => change({ buyerReference })}
          hint={t("contact.buyerReference.hint")}
        />
        <div className="trade-row">
          <TextField
            label={t("contact.endpointScheme")}
            value={contact.endpointScheme}
            onChange={(endpointScheme) => change({ endpointScheme })}
            hint={t("contact.endpointScheme.hint")}
          />
          <TextField
            label={t("contact.endpointId")}
            value={contact.endpointId}
            onChange={(endpointId) => change({ endpointId })}
          />
        </div>
        <div className="trade-row">
          <TextField
            label={t("contact.iban")}
            value={contact.iban}
            onChange={(iban) => change({ iban })}
          />
          <TextField
            label={t("contact.bic")}
            value={contact.bic}
            onChange={(bic) => change({ bic })}
          />
        </div>

        <h3>{t("contact.section.accounts")}</h3>
        {contact.customer && (
          <AccountField
            label={t("contact.incomeAccount")}
            value={contact.incomeAccount}
            onChange={(incomeAccount) => change({ incomeAccount })}
            kinds={["income"]}
            example="Income:Sales"
          />
        )}
        {(contact.supplier || contact.employee) && (
          <AccountField
            label={t("contact.expenseAccount")}
            value={contact.expenseAccount}
            onChange={(expenseAccount) => change({ expenseAccount })}
            kinds={["expense"]}
            example="Expenses:Supplies"
          />
        )}
        {contact.employee && (
          <AccountField
            label={t("contact.cardAccount")}
            value={contact.cardAccount}
            onChange={(cardAccount) => change({ cardAccount })}
            kinds={["liability"]}
            example="Liabilities:Company card"
          />
        )}

        <TextArea
          label={t("contact.notes")}
          value={contact.notes}
          onChange={(notes) => change({ notes })}
        />
        <label className="check">
          <input
            type="checkbox"
            checked={contact.active}
            onChange={(event) => change({ active: event.target.checked })}
          />
          <span>{t("contact.active")}</span>
        </label>
        {editing && !props.draft.deletable && <p className="field-hint">{t("contact.inUse")}</p>}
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
        title={t("contact.confirm.title", { name: props.draft.contact.name })}
        body={t("contact.confirm.body")}
        confirmLabel={t("business.delete")}
        cancelLabel={t("business.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setConfirming(false)}
      />
    </>
  );
}

function numberHint(t: ReturnType<typeof useT>, next: string): string {
  return next === "" ? t("contact.number.none") : t("contact.number.next", { next });
}

function RoleCheck(props: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <label className="check">
      <input
        type="checkbox"
        checked={props.checked}
        onChange={(event) => props.onChange(event.target.checked)}
      />
      <span>{props.label}</span>
    </label>
  );
}

/** A labelled text field, with a hint under it where there is one. */
export function TextField(props: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  hint?: string;
  type?: "text" | "email" | "tel" | "date";
  required?: boolean;
  autoFocus?: boolean;
  maxLength?: number;
  inputMode?: "decimal" | "numeric";
}) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{props.label}</label>
      <input
        id={id}
        type={props.type ?? "text"}
        required={props.required}
        // biome-ignore lint/a11y/noAutofocus: a drawer opened to write in starts at its first field.
        autoFocus={props.autoFocus}
        autoComplete="off"
        spellCheck={false}
        maxLength={props.maxLength}
        inputMode={props.inputMode}
        aria-describedby={props.hint ? `${id}-hint` : undefined}
        value={props.value}
        onChange={(event) => props.onChange(event.target.value)}
      />
      {props.hint && (
        <span id={`${id}-hint`} className="field-hint">
          {props.hint}
        </span>
      )}
    </div>
  );
}

/** A labelled choice from a list. */
export function SelectField(props: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  children: ReactNode;
  hint?: string;
}) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{props.label}</label>
      <select
        id={id}
        value={props.value}
        aria-describedby={props.hint ? `${id}-hint` : undefined}
        onChange={(event) => props.onChange(event.target.value)}
      >
        {props.children}
      </select>
      {props.hint && (
        <span id={`${id}-hint`} className="field-hint">
          {props.hint}
        </span>
      )}
    </div>
  );
}

/** A labelled box for words over several lines. */
export function TextArea(props: {
  label: string;
  value: string;
  onChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{props.label}</label>
      <textarea
        id={id}
        rows={3}
        value={props.value}
        onChange={(event) => props.onChange(event.target.value)}
      />
    </div>
  );
}
