// "Send reminders": each customer with an invoice past due today, what is past due, and the
// reminder that is next for them: a first, a second, then a final notice. Sending one saves
// its letter where the person chooses, keeps a copy with the book and records it, so the next
// goes up a level. Undo asks before taking a reminder back, as it has gone out.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { ReminderDue, RemindersView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { formatDate, today } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import { isNought } from "./openItems";

export function RemindersDrawer(props: {
  open: boolean;
  onClose: () => void;
  /** Says, in words, what was sent and where its letter went. */
  onSent: (message: string) => void;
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
        <Dialog className="drawer drawer-wide">{props.open && <Reminders {...props} />}</Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/** The reminder a level is, as a status: a final notice is the last word, and says so. */
function LevelStatus(props: { t: Translate; level: number }) {
  const final = props.level >= 3;
  return (
    <span className={final ? "status status-warning" : "status"}>
      <Icon name={final ? "warning" : "letter"} size={18} />
      {props.t("reminders.level", { level: props.level })}
    </span>
  );
}

function Reminders(props: { onClose: () => void; onSent: (message: string) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const on = today();
  const view = useQuery({ queryKey: keys.reminders(on), queryFn: () => engine.reminders({ on }) });
  const [sending, setSending] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const [said, setSaid] = useState("");

  async function send(due: ReminderDue) {
    setProblem(null);
    setSaid("");
    setSending(keyOf(due));
    try {
      const place = await engine.sendReminder(
        { contact: due.contact.id, currency: due.currency.code, on },
        t("invoiceFile.pdf"),
      );
      if (place !== null) {
        await queryClient.invalidateQueries({ queryKey: keys.book });
        const words = t("reminders.sent", { name: due.contact.name, level: due.level, place });
        setSaid(words);
        props.onSent(words);
      }
    } catch (error) {
      setProblem(error);
    } finally {
      setSending(null);
    }
  }

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("reminders.title")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("reminders.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <div className="body">
        <p className="register-note" role="status">
          {said}
        </p>
        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
        {view.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, view.error)}</span>
          </div>
        ) : !view.data ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <RemindersBody
            t={t}
            locale={locale}
            view={view.data}
            sending={sending}
            onSend={(due) => void send(due)}
          />
        )}
      </div>
      <footer>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("reminders.close")}
        </button>
      </footer>
    </>
  );
}

const keyOf = (due: ReminderDue) => `${due.contact.id}:${due.currency.id}`;

function RemindersBody(props: {
  t: Translate;
  locale: string;
  view: RemindersView;
  sending: string | null;
  onSend: (due: ReminderDue) => void;
}) {
  const { t, locale, view } = props;
  const date = formatDate(view.on, locale);
  const historyId = useId();
  return (
    <>
      <p>{t("reminders.about", { date })}</p>
      {view.due.length === 0 ? (
        <p className="muted">{t("reminders.none", { date })}</p>
      ) : (
        <ul className="reminder-list">
          {view.due.map((due) => (
            <li key={keyOf(due)} className="reminder-row">
              <div className="reminder-head">
                <Link to="/business/contact/$id" params={{ id: due.contact.id }}>
                  {due.contact.name}
                </Link>
                <span className="num">
                  <Figure amount={due.total} commodity={due.currency} withSymbol showCode />
                </span>
              </div>
              <p className="muted">
                {t("reminders.items", {
                  count: due.items.length,
                  days: Math.max(...due.items.map((item) => item.days)),
                })}
              </p>
              <ul className="reminder-items">
                {due.items.map((item) => (
                  <li key={item.invoice.id}>
                    <Link to="/business/invoice/$id" params={{ id: item.invoice.id }}>
                      {t("reminders.item", {
                        number: item.invoice.number,
                        date: formatDate(item.due, locale),
                        days: item.days,
                      })}
                    </Link>
                    <span className="num">
                      <Figure amount={item.open} commodity={due.currency} />
                    </span>
                  </li>
                ))}
              </ul>
              {due.last !== null && (
                <p className="muted">
                  {t("reminders.last", {
                    level: due.last.level,
                    date: formatDate(due.last.date, locale),
                  })}
                </p>
              )}
              {!isNought(due.credit) && (
                <p className="muted">
                  {t("reminders.credit", {
                    amount: formatAmount(due.credit.replace(/^-/, ""), due.currency, {
                      locale,
                      withSymbol: true,
                    }).text,
                  })}
                </p>
              )}
              <div className="reminder-actions">
                <LevelStatus t={t} level={due.level} />
                <button
                  type="button"
                  className="btn"
                  disabled={props.sending !== null}
                  onClick={() => props.onSend(due)}
                >
                  <Icon name="letter" />
                  {t("reminders.send", { level: due.level })}
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {/* The history is a section of its own: a table's scrolling region set straight in the
          drawer's body would be squeezed to nothing once the body has more than it can show. */}
      <section aria-labelledby={historyId}>
        <h3 id={historyId} className="reminders-history">
          {t("reminders.history")}
        </h3>
        {view.sent.length === 0 ? (
          <p className="muted">{t("reminders.history.none")}</p>
        ) : (
          <TableScroll>
            <table className="table reminders-sent">
              <caption className="sr-only">{t("reminders.history.caption")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("reminders.column.date")}</th>
                  <th scope="col">{t("reminders.column.customer")}</th>
                  <th scope="col">{t("reminders.column.reminder")}</th>
                  <th scope="col" className="num">
                    {t("reminders.column.invoices")}
                  </th>
                  <th scope="col" className="num">
                    {t("reminders.column.total")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {view.sent.map((sent) => (
                  <tr key={sent.id}>
                    <td>{formatDate(sent.date, locale)}</td>
                    <td>
                      <Link to="/business/contact/$id" params={{ id: sent.contact.id }}>
                        {sent.contact.name}
                      </Link>
                    </td>
                    <td>
                      <LevelStatus t={t} level={sent.level} />
                    </td>
                    <td className="num">{sent.items}</td>
                    <td className="num">
                      <Figure amount={sent.total} commodity={sent.currency} showCode />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableScroll>
        )}
      </section>
    </>
  );
}
