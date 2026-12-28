// Making an invoice repeat, or changing how a repeating invoice does: from when, how often and
// until when; whether each invoice is issued at once or left as a draft to look over; and
// whether each is made when the book opens or waits to be entered on the Schedules screen. The
// next dates are shown as the pattern is set. A copy of the invoice becomes the template each
// one is made from, and a template's lines are changed on its own page.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { Frequency, InvoicePage, ScheduleEntryKind } from "../../engine";
import { readerLocale } from "../../format/amount";
import { useT } from "../../i18n";
import {
  draftFromSchedule,
  emptyDraft,
  nextMonth,
  repeatOf,
  type ScheduleDraft,
} from "../schedules/draft";
import { NextDates, RepeatFields } from "../schedules/RepeatFields";
import { DrawerHead, NewAccountNote, ProblemNote, SideDrawer } from "./parts";

/** An invoice repeats; it is not made once at a later date, which a draft dated then does. */
const REPEATING: readonly Frequency[] = ["daily", "weekly", "monthly", "yearly"];

export function RepeatDrawer(props: {
  /** The invoice to repeat, or the template to change; null while the drawer is shut. */
  view: InvoicePage | null;
  onClose: () => void;
  /** Says what was done, with the template the invoices are made from. */
  onDone: (text: string, template: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.view !== null} onClose={props.onClose} wide>
      {props.view && <RepeatForm view={props.view} onClose={props.onClose} onDone={props.onDone} />}
    </SideDrawer>
  );
}

/** Where the form starts: the template's schedule as it is, or monthly from a month on. */
function startingDraft(view: InvoicePage, locale: string): ScheduleDraft {
  if (view.schedule) {
    return draftFromSchedule(view.schedule, locale);
  }
  return {
    ...emptyDraft(nextMonth(view.date), view.currency.code),
    description: view.contact.name,
    entry: "automatic",
  };
}

function RepeatForm(props: {
  view: InvoicePage;
  onClose: () => void;
  onDone: (text: string, template: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const ids = { issue: useId(), entry: useId() };
  const { view } = props;
  const changing = view.kind === "template";
  const [draft, setDraft] = useState<ScheduleDraft>(() => startingDraft(view, locale));
  // A new repeat leaves each invoice to be looked over, which can then be issued; issuing each
  // at once is chosen, not assumed.
  const [issue, setIssue] = useState(changing ? view.repeatIssues : false);
  const [typing, setTyping] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  async function save(event: FormEvent) {
    event.preventDefault();
    const repeat = repeatOf(draft);
    if (repeat === null) {
      setTyping(t("error.schedule.interval"));
      return;
    }
    setTyping(null);
    setProblem(null);
    setBusy(true);
    try {
      const outcome = await engine.dispatch({
        type: "repeatInvoice",
        id: view.id,
        startsOn: draft.startsOn,
        repeat,
        issue,
        entry: draft.entry,
        daysAhead: Math.max(0, Math.min(366, Number.parseInt(draft.daysAhead, 10) || 0)),
        enabled: draft.enabled,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      if (outcome.result.type === "invoiceRepeated") {
        props.onDone(
          t(changing ? "repeatInvoice.done" : "repeatInvoice.done.new"),
          outcome.result.template,
        );
      }
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <DrawerHead
        title={t(changing ? "repeatInvoice.title.edit" : "repeatInvoice.title.new")}
        onClose={props.onClose}
      />
      <form id={formId} className="body schedule-form" onSubmit={save}>
        {!changing && <p>{t("repeatInvoice.intro")}</p>}
        <RepeatFields
          draft={draft}
          onDraft={setDraft}
          frequencies={REPEATING}
          startsLabel={t("repeatInvoice.starts")}
        />
        <NextDates draft={draft} />
        <div className="schedule-pattern">
          <div className="field">
            <label htmlFor={ids.issue}>{t("repeatInvoice.issue")}</label>
            <select
              id={ids.issue}
              value={issue ? "issue" : "draft"}
              onChange={(event) => setIssue(event.target.value === "issue")}
            >
              <option value="draft">{t("repeatInvoice.issue.no")}</option>
              <option value="issue">{t("repeatInvoice.issue.yes")}</option>
            </select>
          </div>
          <div className="field">
            <label htmlFor={ids.entry}>{t("repeatInvoice.entry")}</label>
            <select
              id={ids.entry}
              value={draft.entry}
              onChange={(event) => {
                const entry = event.target.value as ScheduleEntryKind;
                setDraft((current) => ({ ...current, entry }));
              }}
            >
              <option value="automatic">{t("repeatInvoice.entry.automatic")}</option>
              <option value="ask">{t("repeatInvoice.entry.ask")}</option>
            </select>
          </div>
        </div>
        {/* One left as a draft says so when it is issued. */}
        {issue && view.makes && <NewAccountNote account={view.makes} byTheFirst />}
        {changing && (
          <label className="check">
            <input
              type="checkbox"
              checked={draft.enabled}
              onChange={(event) => {
                const enabled = event.target.checked;
                setDraft((current) => ({ ...current, enabled }));
              }}
            />
            <span>{t("schedule.enabled")}</span>
          </label>
        )}
        {typing !== null && (
          <div className="banner banner-warning" role="alert">
            <Icon name="warning" />
            <span>{typing}</span>
          </div>
        )}
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          <Icon name="repeat" />
          {t(changing ? "repeatInvoice.save" : "repeatInvoice.save.new")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}
