// A transaction in full, and everything that has been done to it: when, by whom, and
// what each field and split was before and after. Every change to a book is recorded,
// so this is read from the record, not guessed.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import type { TransactionChange, TransactionHistoryEntry, TransactionView } from "../../engine";
import { toEngineError } from "../../engine";
import { formatDecimal, formatMoment, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeAction, describeError, type Translate, translateOr, useT } from "../../i18n";
import { useBusiness } from "../business/BusinessHead";
import { ProblemNote } from "../business/parts";
import { StateMark } from "./Editor";
import { canMark, TradeMark } from "./TradeMark";
import { TransactionDocuments } from "./TransactionDocuments";

export function TransactionDrawer(props: { id: string | null; onClose: () => void }) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.id !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide">
          {props.id !== null && <TransactionDetails id={props.id} onClose={props.onClose} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function TransactionDetails({ id, onClose }: { id: string; onClose: () => void }) {
  const engine = useEngine();
  const t = useT();
  const transaction = useQuery({
    queryKey: keys.transaction(id),
    queryFn: () => engine.transaction(id),
  });
  const history = useQuery({
    queryKey: keys.transactionHistory(id),
    queryFn: () => engine.transactionHistory(id),
  });
  const business = useBusiness();

  // A deleted transaction is gone from the book, but not from its history.
  const gone =
    transaction.isError && toEngineError(transaction.error).code === "transaction.not_found";
  const entries = history.data?.entries ?? [];
  const description =
    transaction.data?.description ?? entries[entries.length - 1]?.changeSet.detail ?? "";

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("history.details", { description })}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("history.close")}
          onClick={onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <div className="body">
        {transaction.data?.held && (
          <div className="banner banner-warning" role="status">
            <Icon name="document" />
            <span>
              {t("register.held", { number: transaction.data.held.number })}{" "}
              <Link
                to="/business/invoice/$id"
                params={{ id: transaction.data.held.invoice }}
                onClick={onClose}
              >
                {t("register.held.open", { number: transaction.data.held.number })}
              </Link>
            </span>
          </div>
        )}
        {transaction.data && !transaction.data.held && !transaction.data.simple && (
          <div className="banner banner-warning">
            <Icon name="warning" />
            <span>{t("editor.readOnly")}</span>
          </div>
        )}
        {gone && (
          <div className="banner banner-warning">
            <Icon name="warning" />
            <span>{t("history.gone")}</span>
          </div>
        )}
        {transaction.isError && !gone && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, transaction.error)}</span>
          </div>
        )}
        {transaction.data && <Details view={transaction.data} />}
        {/* Who it is with is chosen here, where the register could change it; a posted
            document's is the document's, and a trade's is nobody's. */}
        {transaction.data &&
          business.data?.setUp &&
          !transaction.data.held &&
          transaction.data.trade === null && (
            <WithField key={transaction.data.id} view={transaction.data} />
          )}
        {transaction.data && canMark(transaction.data) && (
          <TradeMark key={transaction.data.id} view={transaction.data} />
        )}
        {transaction.data && <TransactionDocuments view={transaction.data} />}

        <section className="history-section" aria-labelledby={`${id}-history`}>
          <h3 id={`${id}-history`}>{t("history.heading")}</h3>
          {history.isError ? (
            <div className="banner banner-negative" role="alert">
              <Icon name="error" />
              <span>{describeError(t, history.error)}</span>
            </div>
          ) : history.data && entries.length === 0 ? (
            <p className="muted">{t("history.none")}</p>
          ) : (
            <ol className="history-list">
              {entries.map((entry) => (
                <HistoryEntry key={entry.changeSet.id} entry={entry} />
              ))}
            </ol>
          )}
        </section>
      </div>
      {/* A document's posting repeats only as the document does, never as copies of it. */}
      {transaction.data && !transaction.data.held && (
        <footer>
          <Link to="/schedules" search={{ from: id }} className="btn" onClick={onClose}>
            <Icon name="repeat" />
            {t("history.repeat")}
          </Link>
        </footer>
      )}
    </>
  );
}

function Details({ view }: { view: TransactionView }) {
  const t = useT();
  const locale = readerLocale();
  return (
    <>
      <dl className="details">
        <dt>{t("field.date")}</dt>
        <dd>{formatDate(view.date, locale)}</dd>
        {view.number && (
          <>
            <dt>{t("field.number")}</dt>
            <dd>{view.number}</dd>
          </>
        )}
        {view.notes && (
          <>
            <dt>{t("field.notes")}</dt>
            <dd>{view.notes}</dd>
          </>
        )}
        {view.held && view.contact && (
          <>
            <dt>{t("transaction.with")}</dt>
            <dd>
              <Link to="/business/contact/$id" params={{ id: view.contact.id }}>
                {view.contact.name}
              </Link>
            </dd>
          </>
        )}
      </dl>
      <table className="table">
        <caption className="sr-only">{t("history.splits")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("field.account")}</th>
            <th scope="col">{t("field.memo")}</th>
            <th scope="col" className="num">
              {t("field.amount")}
            </th>
            {!view.simple && (
              <th scope="col" className="num">
                {t("field.value")}
              </th>
            )}
            <th scope="col">{t("field.state")}</th>
          </tr>
        </thead>
        <tbody>
          {view.splits.map((split) => (
            <tr key={split.id}>
              <td>{split.accountPath}</td>
              <td>{split.memo}</td>
              <td className="num">
                <Figure
                  amount={split.quantity}
                  commodity={split.commodity}
                  showCode={split.commodity.id !== view.currency.id}
                />
              </td>
              {!view.simple && (
                <td className="num">
                  <Figure amount={split.value} commodity={view.currency} showCode />
                </td>
              )}
              <td>
                <StateMark state={split.state} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** Who a transaction is with, chosen from the book's contacts and kept at once. */
function WithField({ view }: { view: TransactionView }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const id = useId();
  const contacts = useQuery({
    queryKey: keys.contacts("", "", false),
    queryFn: () => engine.contacts({ search: "", inactive: false }),
  });
  const [problem, setProblem] = useState<unknown>(null);
  const [saved, setSaved] = useState(false);
  const listed = contacts.data?.contacts ?? [];
  const current = view.contact;
  // One no longer active is still offered while the transaction is with them.
  const offered =
    current && !listed.some((contact) => contact.id === current.id) ? [current, ...listed] : listed;

  async function choose(contact: string) {
    setProblem(null);
    setSaved(false);
    try {
      await engine.dispatch({
        type: "editTransaction",
        id: view.id,
        date: view.date,
        description: view.description,
        number: view.number ?? "",
        notes: view.notes,
        splits: view.splits.map((split) => ({
          id: split.id,
          account: split.accountId,
          quantity: split.quantity,
          ...(view.simple ? {} : { value: split.value }),
          memo: split.memo,
          action: split.action,
        })),
        confirmReconciled: false,
        contact,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setSaved(true);
    } catch (error) {
      setProblem(error);
    }
  }

  return (
    <div className="field transaction-with">
      <label htmlFor={id}>{t("transaction.with")}</label>
      <select
        id={id}
        value={current?.id ?? ""}
        aria-describedby={`${id}-hint`}
        onChange={(event) => void choose(event.target.value)}
      >
        <option value="">{t("transaction.with.none")}</option>
        {offered.map((contact) => (
          <option key={contact.id} value={contact.id}>
            {contact.name}
          </option>
        ))}
      </select>
      <span id={`${id}-hint`} className="field-hint">
        {t("transaction.with.hint")}
      </span>
      {saved && (
        <span className="status status-positive" role="status">
          <Icon name="check" size={18} />
          {t("transaction.with.saved")}
        </span>
      )}
      <ProblemNote problem={problem} />
    </div>
  );
}

function HistoryEntry({ entry }: { entry: TransactionHistoryEntry }) {
  const t = useT();
  const locale = readerLocale();
  const { changeSet } = entry;
  return (
    <li className="history-entry">
      {/* What was done: an edit, an import, an undo of one. */}
      <strong className="history-action">
        {changeSet.kind !== "do" && (
          <span className="pill">
            {t(changeSet.kind === "undo" ? "history.undo" : "history.redo")}
          </span>
        )}
        {describeAction(t, changeSet)}
      </strong>
      <div className="history-meta">
        <time dateTime={changeSet.at}>{formatMoment(changeSet.at, locale)}</time>
        <span className="muted">{t("history.by", { actor: entry.actor })}</span>
      </div>
      <ul className="history-changes">
        {entry.changes.map((change, index) => (
          // A recorded change set never changes order, so its position is its identity.
          // biome-ignore lint/suspicious/noArrayIndexKey: the list is fixed once recorded.
          <li key={index}>{describeChange(t, change, locale)}</li>
        ))}
      </ul>
    </li>
  );
}

/** One change in words: “Description: Market → Farmers’ market”. */
export function describeChange(t: Translate, change: TransactionChange, locale: string): string {
  switch (change.type) {
    case "created":
      return t("history.created");
    case "deleted":
      return t("history.deleted");
    case "field":
      return t("history.field", {
        field: fieldName(t, change.field),
        before: fieldValue(t, change.field, change.before, locale),
        after: fieldValue(t, change.field, change.after, locale),
      });
    case "splitAdded":
    case "splitRemoved":
      return t(change.type === "splitAdded" ? "history.splitAdded" : "history.splitRemoved", {
        account: change.account,
        amount: `${formatDecimal(change.amount, locale).text} ${change.commodity}`,
      });
    case "splitChanged":
      return t("history.splitChanged", {
        account: change.account,
        field: fieldName(t, change.field),
        before: fieldValue(t, change.field, change.before, locale),
        after: fieldValue(t, change.field, change.after, locale),
      });
    case "documentLinked":
    case "documentUnlinked":
      return t(
        change.type === "documentLinked" ? "history.documentLinked" : "history.documentUnlinked",
        { title: change.title || t("history.documentGone") },
      );
  }
}

function fieldName(t: Translate, field: string): string {
  return translateOr(t, `field.${field}`, field);
}

function fieldValue(t: Translate, field: string, value: string, locale: string): string {
  if (value === "") {
    return t("history.blank");
  }
  switch (field) {
    case "date":
      return formatDate(value, locale);
    case "amount":
    case "value":
      return formatDecimal(value, locale).text;
    case "state":
      return translateOr(t, `state.${value}`, value);
    default:
      return value;
  }
}
