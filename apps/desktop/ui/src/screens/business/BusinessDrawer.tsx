// The business's own details: its name, address and logo, how to reach it, its tax ids, how it
// is paid, the language of its invoices, its terms, and the accounts that hold what customers owe
// it and what it owes suppliers. The first time they are saved, its numbering series are made.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import type { AccountRef, BusinessDetailsInput, BusinessView } from "../../engine";
import { type MessageId, useT } from "../../i18n";
import { AddressFields } from "./AddressFields";
import { LogoField } from "./Logo";
import { AccountField, DrawerHead, ProblemNote, SideDrawer } from "./parts";

export function BusinessDrawer(props: {
  view: BusinessView | null;
  isOpen: boolean;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.isOpen && props.view !== null} onClose={props.onClose}>
      {props.view && <BusinessForm {...props} view={props.view} />}
    </SideDrawer>
  );
}

const RECEIVABLE = "Assets:Accounts receivable";
const PAYABLE = "Liabilities:Accounts payable";
const DISCOUNT_ALLOWED = "Expenses:Discounts allowed";
const DISCOUNT_RECEIVED = "Income:Discounts received";
const WRITE_OFF = "Expenses:Written off";

/** The accounts for what is owed that share a currency with the one new documents go to. */
function several(accounts: readonly AccountRef[], usual: string): AccountRef[] {
  const currency = accounts.find((account) => account.path === usual)?.commodity.code;
  return accounts.filter((account) => account.commodity.code === currency);
}

/** Several accounts for what is owed, as a book from GnuCash can have: none is to be chosen. */
function SeveralAccounts(props: { label: string; accounts: AccountRef[]; hint: string }) {
  const id = useId();
  return (
    <div className="field">
      <span id={id} className="field-label">
        {props.label}
      </span>
      <ul className="several-accounts" aria-labelledby={id}>
        {props.accounts.map((account) => (
          <li key={account.id}>{account.path}</li>
        ))}
      </ul>
      <span className="field-hint">{props.hint}</span>
    </div>
  );
}

function BusinessForm(props: {
  view: BusinessView;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const terms = useQuery({ queryKey: keys.terms, queryFn: () => engine.terms() });
  const [draft, setDraft] = useState<BusinessDetailsInput>({
    ...props.view.details,
    language: props.view.details.language || "en",
    receivable: props.view.details.receivable || RECEIVABLE,
    payable: props.view.details.payable || PAYABLE,
  });
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const change = (patch: Partial<BusinessDetailsInput>) =>
    setDraft((current) => ({ ...current, ...patch }));
  const ids = {
    name: useId(),
    contact: useId(),
    email: useId(),
    phone: useId(),
    website: useId(),
    vatId: useId(),
    taxNumber: useId(),
    registration: useId(),
    permit: useId(),
    iban: useId(),
    bic: useId(),
    paymentWords: useId(),
    language: useId(),
    terms: useId(),
  };

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    try {
      await engine.dispatch({ type: "setBusinessDetails", ...draft });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("businessDetails.saved"));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const text = (
    id: string,
    label: MessageId,
    value: string,
    onChange: (value: string) => void,
    hint?: MessageId,
    type: "text" | "email" | "tel" | "url" = "text",
  ) => (
    <div className="field">
      <label htmlFor={id}>{t(label)}</label>
      <input
        id={id}
        type={type}
        autoComplete="off"
        spellCheck={false}
        aria-describedby={hint ? `${id}-hint` : undefined}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
      {hint && (
        <span id={`${id}-hint`} className="field-hint">
          {t(hint)}
        </span>
      )}
    </div>
  );

  return (
    <>
      <DrawerHead
        title={props.view.setUp ? t("businessDetails.title.edit") : t("businessDetails.title.new")}
        onClose={props.onClose}
      />
      <form id={formId} className="body" onSubmit={save}>
        <h3>{t("businessDetails.section.business")}</h3>
        <div className="field">
          <label htmlFor={ids.name}>{t("businessDetails.name")}</label>
          <input
            id={ids.name}
            type="text"
            required
            // biome-ignore lint/a11y/noAutofocus: the drawer was opened to write this.
            autoFocus
            autoComplete="off"
            spellCheck={false}
            value={draft.name}
            onChange={(event) => change({ name: event.target.value })}
          />
        </div>
        <AddressFields value={draft.address} onChange={(address) => change({ address })} />
        <LogoField
          logo={draft.logo}
          file={draft.logoFile}
          onChange={(logo, logoFile) => change({ logo, logoFile })}
        />

        <h3>{t("businessDetails.section.reach")}</h3>
        {text(ids.contact, "businessDetails.contact", draft.contact, (contact) =>
          change({ contact }),
        )}
        {text(
          ids.email,
          "businessDetails.email",
          draft.email,
          (email) => change({ email }),
          undefined,
          "email",
        )}
        {text(
          ids.phone,
          "businessDetails.phone",
          draft.phone,
          (phone) => change({ phone }),
          undefined,
          "tel",
        )}
        {text(ids.website, "businessDetails.website", draft.website, (website) =>
          change({ website }),
        )}

        <h3>{t("businessDetails.section.tax")}</h3>
        {text(ids.vatId, "businessDetails.vatId", draft.vatId, (vatId) => change({ vatId }))}
        {text(ids.taxNumber, "businessDetails.taxNumber", draft.taxNumber, (taxNumber) =>
          change({ taxNumber }),
        )}
        {text(
          ids.registration,
          "businessDetails.registration",
          draft.registration,
          (registration) => change({ registration }),
        )}
        {text(
          ids.permit,
          "businessDetails.salesTaxPermit",
          draft.salesTaxPermit,
          (salesTaxPermit) => change({ salesTaxPermit }),
        )}
        <label className="check">
          <input
            type="checkbox"
            checked={draft.smallBusiness}
            onChange={(event) => change({ smallBusiness: event.target.checked })}
          />
          <span>{t("businessDetails.smallBusiness")}</span>
        </label>

        <h3>{t("businessDetails.section.paying")}</h3>
        {text(ids.iban, "businessDetails.iban", draft.iban, (iban) => change({ iban }))}
        {text(ids.bic, "businessDetails.bic", draft.bic, (bic) => change({ bic }))}
        <div className="field">
          <label htmlFor={ids.paymentWords}>{t("businessDetails.paymentWords")}</label>
          <textarea
            id={ids.paymentWords}
            rows={3}
            aria-describedby={`${ids.paymentWords}-hint`}
            value={draft.paymentWords}
            onChange={(event) => change({ paymentWords: event.target.value })}
          />
          <span id={`${ids.paymentWords}-hint`} className="field-hint">
            {t("businessDetails.paymentWords.hint")}
          </span>
        </div>
        <div className="field">
          <label htmlFor={ids.language}>{t("businessDetails.language")}</label>
          <select
            id={ids.language}
            value={draft.language}
            onChange={(event) => change({ language: event.target.value })}
          >
            {props.view.languages.map((code) => (
              <option key={code} value={code}>
                {t(code === "de" ? "language.de" : "language.en")}
              </option>
            ))}
          </select>
        </div>
        <div className="field">
          <label htmlFor={ids.terms}>{t("businessDetails.terms")}</label>
          <select
            id={ids.terms}
            value={draft.terms}
            onChange={(event) => change({ terms: event.target.value })}
          >
            <option value="">{t("businessDetails.terms.none")}</option>
            {(terms.data?.terms ?? [])
              .filter((one) => one.terms.active || one.id === draft.terms)
              .map((one) => (
                <option key={one.id} value={one.id}>
                  {one.terms.name}
                </option>
              ))}
          </select>
        </div>

        <h3>{t("businessDetails.section.accounts")}</h3>
        {several(props.view.receivable, props.view.details.receivable).length > 1 ? (
          <SeveralAccounts
            label={t("businessDetails.receivable")}
            accounts={several(props.view.receivable, props.view.details.receivable)}
            hint={t("businessDetails.receivable.several", {
              account: props.view.details.receivable,
            })}
          />
        ) : (
          <AccountField
            label={t("businessDetails.receivable")}
            value={draft.receivable}
            onChange={(receivable) => change({ receivable })}
            kinds={["asset"]}
            example={RECEIVABLE}
          />
        )}
        {several(props.view.payable, props.view.details.payable).length > 1 ? (
          <SeveralAccounts
            label={t("businessDetails.payable")}
            accounts={several(props.view.payable, props.view.details.payable)}
            hint={t("businessDetails.payable.several", { account: props.view.details.payable })}
          />
        ) : (
          <AccountField
            label={t("businessDetails.payable")}
            value={draft.payable}
            onChange={(payable) => change({ payable })}
            kinds={["liability"]}
            example={PAYABLE}
          />
        )}
        <AccountField
          label={t("businessDetails.discountAllowed")}
          value={draft.discountAllowed}
          onChange={(discountAllowed) => change({ discountAllowed })}
          kinds={["expense"]}
          example={DISCOUNT_ALLOWED}
          hint={t("businessDetails.optional", {
            hint: t("business.account.hint", { example: DISCOUNT_ALLOWED }),
          })}
        />
        <AccountField
          label={t("businessDetails.discountReceived")}
          value={draft.discountReceived}
          onChange={(discountReceived) => change({ discountReceived })}
          kinds={["income"]}
          example={DISCOUNT_RECEIVED}
          hint={t("businessDetails.optional", {
            hint: t("business.account.hint", { example: DISCOUNT_RECEIVED }),
          })}
        />
        <AccountField
          label={t("businessDetails.writeOff")}
          value={draft.writeOff}
          onChange={(writeOff) => change({ writeOff })}
          kinds={["expense", "income"]}
          example={WRITE_OFF}
          hint={t("businessDetails.optional", {
            hint: t("business.account.hint", { example: WRITE_OFF }),
          })}
        />
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("business.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}
