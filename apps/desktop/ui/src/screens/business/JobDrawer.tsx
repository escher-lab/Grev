// A job, made or changed: who it is for, its name and number, the customer's reference, the
// rate its lines are charged at, notes, and whether it is open. A job stays with the contact it
// was made for. One nothing names can be deleted; one in use is closed instead.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import { readerLocale } from "../../format/amount";
import { useT } from "../../i18n";
import { DrawerHead, decimalOf, ProblemNote, SideDrawer } from "./parts";

export interface JobDraft {
  /** The job being changed; absent for a new one. */
  id?: string;
  /** The contact it is for, by id. */
  contact: string;
  number: string;
  name: string;
  reference: string;
  /** As typed, the reader's way. */
  rate: string;
  notes: string;
  open: boolean;
  /** How many documents and lines name it, for a job being changed. */
  uses?: number;
}

/** A new job, for a contact if one is given. */
export function blankJob(contact = ""): JobDraft {
  return { contact, number: "", name: "", reference: "", rate: "", notes: "", open: true };
}

export function JobDrawer(props: {
  draft: JobDraft | null;
  onClose: () => void;
  /** Says what was done, with the job it was done to. */
  onDone: (text: string, id: string) => void;
  /** Hears that the job is being deleted, or is to stay after all. */
  onDeleting?: (deleting: boolean) => void;
  /** Hears of it in place of `onDone` once the job is deleted, and the page with it. */
  onDeleted?: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.draft !== null} onClose={props.onClose}>
      {props.draft && (
        <JobForm
          draft={props.draft}
          onClose={props.onClose}
          onDone={props.onDone}
          onDeleting={props.onDeleting}
          onDeleted={props.onDeleted}
        />
      )}
    </SideDrawer>
  );
}

function JobForm(props: {
  draft: JobDraft;
  onClose: () => void;
  onDone: (text: string, id: string) => void;
  onDeleting?: (deleting: boolean) => void;
  onDeleted?: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const ids = {
    contact: useId(),
    name: useId(),
    number: useId(),
    reference: useId(),
    rate: useId(),
    notes: useId(),
  };
  const contacts = useQuery({
    queryKey: keys.contacts("", "", false),
    queryFn: () => engine.contacts({ search: "", inactive: false }),
  });
  const [draft, setDraft] = useState(props.draft);
  const [typing, setTyping] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const change = (patch: Partial<JobDraft>) => setDraft((current) => ({ ...current, ...patch }));
  // A job is for a customer, or a supplier whose own work it groups.
  const offered = (contacts.data?.contacts ?? []).filter(
    (contact) => contact.customer || contact.supplier,
  );
  const contact = draft.contact === "" ? (offered[0]?.id ?? "") : draft.contact;
  const editing = draft.id !== undefined;

  async function save(event: FormEvent) {
    event.preventDefault();
    const rate = decimalOf(draft.rate, locale);
    if (rate === null || rate.startsWith("-")) {
      setTyping(t("job.rate.invalid"));
      return;
    }
    setTyping(null);
    setProblem(null);
    setBusy(true);
    try {
      const outcome = await engine.dispatch({
        type: "saveJob",
        ...(draft.id ? { id: draft.id } : {}),
        contact,
        number: draft.number.trim(),
        name: draft.name.trim(),
        reference: draft.reference.trim(),
        rate,
        notes: draft.notes,
        open: draft.open,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      if (outcome.result.type === "jobSaved") {
        props.onDone(t("job.saved", { name: draft.name.trim() }), outcome.result.id);
      }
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
    setDeleting(false);
    props.onDeleting?.(true);
    try {
      await engine.dispatch({ type: "deleteJob", id: draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onClose();
      (props.onDeleted ?? props.onDone)(t("job.deleted", { name: props.draft.name }), draft.id);
    } catch (error) {
      props.onDeleting?.(false);
      setProblem(error);
    }
  }

  return (
    <>
      <DrawerHead title={t(editing ? "job.title.edit" : "job.title.new")} onClose={props.onClose} />
      <form id={formId} className="body" onSubmit={save}>
        {!editing &&
          (contacts.data && offered.length === 0 ? (
            <div className="banner banner-warning" role="status">
              <Icon name="warning" />
              <span>
                {t("job.noContacts")}{" "}
                <Link to="/business/contacts" onClick={props.onClose}>
                  {t("invoices.new.addContact")}
                </Link>
              </span>
            </div>
          ) : (
            <div className="field">
              <label htmlFor={ids.contact}>{t("job.contact")}</label>
              <select
                id={ids.contact}
                aria-describedby={`${ids.contact}-hint`}
                value={contact}
                onChange={(event) => change({ contact: event.target.value })}
              >
                {offered.map((one) => (
                  <option key={one.id} value={one.id}>
                    {one.name}
                  </option>
                ))}
              </select>
              <span id={`${ids.contact}-hint`} className="field-hint">
                {t("job.contact.hint")}
              </span>
            </div>
          ))}
        <div className="field">
          <label htmlFor={ids.name}>{t("job.name")}</label>
          <input
            id={ids.name}
            type="text"
            required
            // biome-ignore lint/a11y/noAutofocus: the drawer was opened to write this.
            autoFocus
            value={draft.name}
            onChange={(event) => change({ name: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor={ids.number}>{t("job.number")}</label>
          <input
            id={ids.number}
            type="text"
            autoComplete="off"
            spellCheck={false}
            aria-describedby={`${ids.number}-hint`}
            value={draft.number}
            onChange={(event) => change({ number: event.target.value })}
          />
          <span id={`${ids.number}-hint`} className="field-hint">
            {t("job.number.hint")}
          </span>
        </div>
        <div className="field">
          <label htmlFor={ids.reference}>{t("job.reference")}</label>
          <input
            id={ids.reference}
            type="text"
            autoComplete="off"
            spellCheck={false}
            aria-describedby={`${ids.reference}-hint`}
            value={draft.reference}
            onChange={(event) => change({ reference: event.target.value })}
          />
          <span id={`${ids.reference}-hint`} className="field-hint">
            {t("job.reference.hint")}
          </span>
        </div>
        <div className="field">
          <label htmlFor={ids.rate}>{t("job.rate")}</label>
          <input
            id={ids.rate}
            type="text"
            inputMode="decimal"
            className="invoice-figure"
            spellCheck={false}
            aria-describedby={`${ids.rate}-hint`}
            value={draft.rate}
            onChange={(event) => change({ rate: event.target.value })}
          />
          {typing === null ? (
            <span id={`${ids.rate}-hint`} className="field-hint">
              {t("job.rate.hint")}
            </span>
          ) : (
            <span id={`${ids.rate}-hint`} className="field-error" role="alert">
              {typing}
            </span>
          )}
        </div>
        <div className="field">
          <label htmlFor={ids.notes}>{t("job.notes")}</label>
          <textarea
            id={ids.notes}
            rows={3}
            value={draft.notes}
            onChange={(event) => change({ notes: event.target.value })}
          />
        </div>
        {editing && (
          <label className="check">
            <input
              type="checkbox"
              checked={draft.open}
              onChange={(event) => change({ open: event.target.checked })}
            />
            <span>{t("job.open")}</span>
          </label>
        )}
        {editing && (draft.uses ?? 0) > 0 && (
          <p className="field-hint">{t("job.inUse", { count: draft.uses ?? 0 })}</p>
        )}
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button
          type="submit"
          form={formId}
          className="btn btn-primary"
          disabled={busy || contact === ""}
        >
          {t("job.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
        {editing && (draft.uses ?? 0) === 0 && (
          <button type="button" className="btn btn-danger" onClick={() => setDeleting(true)}>
            <Icon name="trash" />
            {t("job.delete")}
          </button>
        )}
      </footer>
      <ConfirmDialog
        isOpen={deleting}
        title={t("job.delete.title")}
        body={t("job.delete.body")}
        confirmLabel={t("job.delete")}
        cancelLabel={t("business.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setDeleting(false)}
      />
    </>
  );
}
