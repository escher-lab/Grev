// Making or changing a budget: its name, how long each period is, its first month and how
// many periods it has. A new one can begin from what each account did over the twelve
// months before its first.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import type { BudgetInput, BudgetPeriodKind, BudgetSummary } from "../../engine";
import { describeError, useT } from "../../i18n";

const PERIODS: readonly BudgetPeriodKind[] = ["month", "quarter", "year"];

/** A budget as the drawer holds it. */
export interface BudgetDraft {
  /** The budget being changed; absent for a new one. */
  id?: string;
  name: string;
  period: BudgetPeriodKind;
  /** The first month, as YYYY-MM. */
  startsOn: string;
  periods: string;
  fromLastYear: boolean;
}

/** A new budget for the year a day falls in, by the month, from last year's figures. */
export function newBudgetDraft(day: string): BudgetDraft {
  const year = day.slice(0, 4);
  return { name: year, period: "month", startsOn: `${year}-01`, periods: "12", fromLastYear: true };
}

export function budgetDraftOf(budget: BudgetSummary): BudgetDraft {
  return {
    id: budget.id,
    name: budget.name,
    period: budget.period,
    startsOn: budget.startsOn.slice(0, 7),
    periods: String(budget.periods),
    fromLastYear: false,
  };
}

export function BudgetDrawer(props: {
  draft: BudgetDraft | null;
  onClose: () => void;
  /** Called once saved or deleted, with words to announce and the budget to show. */
  onDone: (text: string, budget: string | null) => void;
  /** Hears which budget is being deleted, and null once that has come to its end. */
  onDeleting: (budget: string | null) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.draft !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer">
          {props.draft && <BudgetForm {...props} draft={props.draft} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function BudgetForm(props: {
  draft: BudgetDraft;
  onClose: () => void;
  onDone: (text: string, budget: string | null) => void;
  onDeleting: (budget: string | null) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const formId = useId();
  const ids = { name: useId(), period: useId(), starts: useId(), periods: useId() };
  const [draft, setDraft] = useState(props.draft);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const change = (patch: Partial<BudgetDraft>) => setDraft((current) => ({ ...current, ...patch }));
  const editing = draft.id !== undefined;

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    const input: BudgetInput = {
      name: draft.name,
      period: draft.period,
      startsOn: draft.startsOn,
      periods: Number.parseInt(draft.periods, 10) || 0,
      fromLastYear: !editing && draft.fromLastYear,
    };
    try {
      const outcome = await engine.dispatch(
        draft.id
          ? { type: "editBudget", id: draft.id, budget: input }
          : { type: "createBudget", ...input },
      );
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const id = "id" in outcome.result ? outcome.result.id : null;
      props.onDone(t("budgets.savedBudget", { name: draft.name.trim() }), id);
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
    setConfirming(false);
    props.onDeleting(draft.id);
    try {
      await engine.dispatch({ type: "deleteBudget", id: draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("budgets.deletedBudget", { name: props.draft.name }), null);
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      props.onDeleting(null);
    }
  }

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t(editing ? "budget.title.edit" : "budget.title.new")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("budget.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <form id={formId} className="body budget-form" onSubmit={save}>
        <div className="field">
          <label htmlFor={ids.name}>{t("budget.name")}</label>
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
          <label htmlFor={ids.period}>{t("budget.period")}</label>
          <select
            id={ids.period}
            value={draft.period}
            disabled={editing}
            aria-describedby={editing ? `${ids.period}-hint` : undefined}
            onChange={(event) => {
              // A year's worth of the new length, as a start.
              const period = event.target.value as BudgetPeriodKind;
              change({ period, periods: String(12 / months(period)) });
            }}
          >
            {PERIODS.map((period) => (
              <option key={period} value={period}>
                {t("budget.period.option", { unit: period })}
              </option>
            ))}
          </select>
          {editing && (
            <span id={`${ids.period}-hint`} className="field-hint">
              {t("budget.period.fixed")}
            </span>
          )}
        </div>
        <div className="budget-pattern">
          <div className="field">
            <label htmlFor={ids.starts}>{t("budget.start")}</label>
            <input
              id={ids.starts}
              type="month"
              required
              value={draft.startsOn}
              onChange={(event) => change({ startsOn: event.target.value })}
            />
          </div>
          <div className="field">
            <label htmlFor={ids.periods}>{t("budget.count", { unit: draft.period })}</label>
            <input
              id={ids.periods}
              type="number"
              min={1}
              max={240}
              required
              value={draft.periods}
              onChange={(event) => change({ periods: event.target.value })}
            />
          </div>
        </div>
        {!editing && (
          <label className="check">
            <input
              type="checkbox"
              checked={draft.fromLastYear}
              onChange={(event) => change({ fromLastYear: event.target.checked })}
            />
            <span>
              {t("budget.fromLastYear")}
              <span className="field-hint budget-hint">{t("budget.fromLastYear.hint")}</span>
            </span>
          </label>
        )}

        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </form>

      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("budget.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("budget.cancel")}
        </button>
        {editing && (
          <button type="button" className="btn btn-danger" onClick={() => setConfirming(true)}>
            {t("budget.delete")}
          </button>
        )}
      </footer>
      <ConfirmDialog
        isOpen={confirming}
        title={t("budget.confirm.title")}
        body={t("budget.confirm.body")}
        confirmLabel={t("budget.delete")}
        cancelLabel={t("budget.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setConfirming(false)}
      />
    </>
  );
}

function months(period: BudgetPeriodKind): number {
  return period === "month" ? 1 : period === "quarter" ? 3 : 12;
}
