// Making up what still differs between the book and the statement: the difference is
// posted to an account the person chooses, dated the statement's date, and reconciled
// with everything ticked.

import { type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import type { AccountView, ReconcileAdjustment } from "../../engine";
import { useT } from "../../i18n";

export function AdjustmentDialog(props: {
  isOpen: boolean;
  /** The difference, as the reader writes figures. */
  amount: string;
  /** The statement's date, as the reader writes dates. */
  date: string;
  /** Accounts the difference can go to. */
  accounts: readonly AccountView[];
  onConfirm: (adjustment: ReconcileAdjustment) => void;
  onCancel: () => void;
}) {
  return (
    <ModalOverlay
      className="dialog-backdrop"
      isOpen={props.isOpen}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onCancel();
        }
      }}
    >
      <Modal className="dialog-modal">
        <Dialog className="dialog">{props.isOpen && <AdjustmentForm {...props} />}</Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function AdjustmentForm(props: {
  amount: string;
  date: string;
  accounts: readonly AccountView[];
  onConfirm: (adjustment: ReconcileAdjustment) => void;
  onCancel: () => void;
}) {
  const t = useT();
  const accountId = useId();
  const descriptionId = useId();
  const [account, setAccount] = useState("");
  const [description, setDescription] = useState(t("reconcile.adjustment.default"));

  function submit(event: FormEvent) {
    event.preventDefault();
    if (account === "") {
      return;
    }
    props.onConfirm({
      account,
      ...(description.trim() ? { description: description.trim() } : {}),
    });
  }

  return (
    <form className="adjustment-form" onSubmit={submit}>
      <Heading slot="title" level={2}>
        {t("reconcile.adjustment.title")}
      </Heading>
      <p>{t("reconcile.adjustment.body", { amount: props.amount, date: props.date })}</p>
      <div className="field">
        <label htmlFor={accountId}>{t("reconcile.adjustment.account")}</label>
        <select
          id={accountId}
          required
          // biome-ignore lint/a11y/noAutofocus: the dialog was opened to choose this.
          autoFocus
          value={account}
          onChange={(event) => setAccount(event.target.value)}
        >
          <option value="" disabled>
            {t("reconcile.adjustment.account.none")}
          </option>
          {props.accounts.map((candidate) => (
            <option key={candidate.id} value={candidate.id}>
              {candidate.path}
            </option>
          ))}
        </select>
      </div>
      <div className="field">
        <label htmlFor={descriptionId}>{t("reconcile.adjustment.description")}</label>
        <input
          id={descriptionId}
          type="text"
          value={description}
          onChange={(event) => setDescription(event.target.value)}
        />
      </div>
      <div className="dialog-actions">
        <button type="submit" className="btn btn-primary" disabled={account === ""}>
          {t("reconcile.adjustment.confirm")}
        </button>
        <button type="button" className="btn" onClick={props.onCancel}>
          {t("reconcile.adjustment.cancel")}
        </button>
      </div>
    </form>
  );
}
