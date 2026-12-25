// Which accounts a cash flow counts as cash: ticked from the book's asset accounts, kept in the
// report's address. With none chosen, the engine counts the accounts statements come into, or
// those money moved through.

import { useQuery } from "@tanstack/react-query";
import { type CSSProperties, type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";

export function CashDrawer(props: {
  open: boolean;
  /** The accounts counted now, by id. */
  chosen: readonly string[];
  onClose: () => void;
  /** Ids, or none to go back to the accounts the engine would choose. */
  onChoose: (ids: readonly string[]) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.open}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer">{props.open && <CashForm {...props} />}</Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function CashForm(props: {
  chosen: readonly string[];
  onClose: () => void;
  onChoose: (ids: readonly string[]) => void;
}) {
  const engine = useEngine();
  const t = useT();
  const formId = useId();
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const [ticked, setTicked] = useState<ReadonlySet<string>>(() => new Set(props.chosen));
  const assets = offeredAccounts(accounts.data?.accounts ?? [], {
    kinds: ["asset"],
    groups: true,
    chosen: props.chosen,
  });

  function save(event: FormEvent) {
    event.preventDefault();
    props.onChoose([...ticked]);
    props.onClose();
  }

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("report.cash.title")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("yearStart.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <form id={formId} className="body" onSubmit={save}>
        <p className="muted">{t("report.cash.hint")}</p>
        <fieldset className="cash-choices">
          <legend className="sr-only">{t("report.cash.title")}</legend>
          {assets.map((account) => (
            <label
              key={account.id}
              className="cash-choice"
              style={{ "--depth": account.depth } as CSSProperties}
            >
              <input
                type="checkbox"
                disabled={account.placeholder}
                checked={ticked.has(account.id)}
                onChange={(event) =>
                  setTicked((current) => {
                    const next = new Set(current);
                    if (event.target.checked) {
                      next.add(account.id);
                    } else {
                      next.delete(account.id);
                    }
                    return next;
                  })
                }
              />
              <span>
                {account.name}
                {account.commodity.code !== accounts.data?.baseCurrency.code && (
                  <span className="muted"> · {account.commodity.code}</span>
                )}
              </span>
            </label>
          ))}
        </fieldset>
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary">
          {t("report.cash.save")}
        </button>
        <button
          type="button"
          className="btn"
          onClick={() => {
            props.onChoose([]);
            props.onClose();
          }}
        >
          {t("report.cash.usual")}
        </button>
      </footer>
    </>
  );
}
