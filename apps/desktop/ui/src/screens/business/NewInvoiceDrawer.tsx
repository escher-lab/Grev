// Starting a document: who it is with, and its date. The draft is made at once, empty, and
// opens on its own page, where its lines are written.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate } from "@tanstack/react-router";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { ContactRole, InvoiceKind } from "../../engine";
import { today } from "../../format/entry";
import { type MessageId, useT } from "../../i18n";
import { DrawerHead, ProblemNote, SideDrawer } from "./parts";

/** The role a document's contact must have. */
export function roleOf(kind: InvoiceKind): ContactRole {
  switch (kind) {
    case "invoice":
    case "credit_note":
    case "quote":
    case "template":
      return "customer";
    case "voucher":
      return "employee";
    default:
      return "supplier";
  }
}

export function NewInvoiceDrawer(props: {
  kind: InvoiceKind | null;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.kind !== null} onClose={props.onClose}>
      {props.kind && <NewForm kind={props.kind} onClose={props.onClose} />}
    </SideDrawer>
  );
}

function NewForm(props: { kind: InvoiceKind; onClose: () => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const t = useT();
  const formId = useId();
  const ids = { contact: useId(), date: useId() };
  const role = roleOf(props.kind);
  const contacts = useQuery({
    queryKey: keys.contacts(role, "", false),
    queryFn: () => engine.contacts({ role, search: "", inactive: false }),
  });
  const [chosen, setChosen] = useState("");
  const [date, setDate] = useState(today());
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const listed = contacts.data?.contacts ?? [];
  const contact = chosen === "" ? (listed[0]?.id ?? "") : chosen;

  async function start(event: FormEvent) {
    event.preventDefault();
    if (contact === "") {
      return;
    }
    setProblem(null);
    setBusy(true);
    try {
      const outcome = await engine.dispatch({
        type: "saveInvoice",
        kind: props.kind,
        contact,
        date,
        theirNumber: "",
        orderRef: "",
        buyerRef: "",
        notes: "",
        memo: "",
        job: "",
        lines: [],
        costs: [],
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      if (outcome.result.type === "invoiceSaved") {
        props.onClose();
        await navigate({ to: "/business/invoice/$id", params: { id: outcome.result.id } });
      }
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <DrawerHead title={t(`invoices.new.${props.kind}` as MessageId)} onClose={props.onClose} />
      <form id={formId} className="body" onSubmit={start}>
        {contacts.data && listed.length === 0 ? (
          <div className="banner banner-warning" role="status">
            <Icon name="warning" />
            <span>
              {t(`invoices.new.noContacts.${role}` as MessageId)}{" "}
              <Link to="/business/contacts" onClick={props.onClose}>
                {t("invoices.new.addContact")}
              </Link>
            </span>
          </div>
        ) : (
          <div className="field">
            <label htmlFor={ids.contact}>{t(`invoices.new.contact.${role}` as MessageId)}</label>
            <select
              id={ids.contact}
              // biome-ignore lint/a11y/noAutofocus: the drawer was opened to choose this.
              autoFocus
              value={contact}
              onChange={(event) => setChosen(event.target.value)}
            >
              {listed.map((listedContact) => (
                <option key={listedContact.id} value={listedContact.id}>
                  {listedContact.name}
                </option>
              ))}
            </select>
          </div>
        )}
        <div className="field">
          <label htmlFor={ids.date}>{t("invoices.new.date")}</label>
          <input
            id={ids.date}
            type="date"
            required
            value={date}
            onChange={(event) => setDate(event.target.value)}
          />
        </div>
        <p className="field-hint">{t("invoices.new.hint")}</p>
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button
          type="submit"
          form={formId}
          className="btn btn-primary"
          disabled={busy || contact === ""}
        >
          {t("invoices.new.start")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}
