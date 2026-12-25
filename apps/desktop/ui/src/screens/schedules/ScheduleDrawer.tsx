// Making or changing a schedule: what it is called, where the money comes from and goes,
// how it repeats, and how its dates are entered. Its next dates are shown as the pattern
// is set, so a schedule can be tried before it is saved.

import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import type { AccountView, CommodityView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { canonical } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";
import { blankRow, type DraftRow, isSimple, type ScheduleDraft, toInput } from "./draft";
import { NextDates, RepeatFields } from "./RepeatFields";

export function ScheduleDrawer(props: {
  draft: ScheduleDraft | null;
  accounts: readonly AccountView[];
  /** The currencies of the book, to find the draft's. */
  commodities: readonly CommodityView[];
  onClose: () => void;
  onSaved: (text: string) => void;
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
        <Dialog className="drawer drawer-wide">
          {props.draft && <ScheduleForm {...props} draft={props.draft} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function ScheduleForm(props: {
  draft: ScheduleDraft;
  accounts: readonly AccountView[];
  commodities: readonly CommodityView[];
  onClose: () => void;
  onSaved: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const ids = {
    description: useId(),
    amount: useId(),
    entry: useId(),
    daysAhead: useId(),
  };
  const [draft, setDraft] = useState(props.draft);
  const [problem, setProblem] = useState<unknown>(null);
  const [shownProblem, setShownProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const change = (patch: Partial<ScheduleDraft>) =>
    setDraft((current) => ({ ...current, ...patch }));
  // One account each side shares one amount; with more, each row has its own. Moving
  // between the two carries the amount across.
  const setSide = (side: "from" | "to", rows: DraftRow[]) =>
    setDraft((current) => {
      const next = { ...current, [side]: rows };
      if (isSimple(current) && !isSimple(next)) {
        const existing = new Set([...current.from, ...current.to].map((row) => row.key));
        const seed = (row: DraftRow) =>
          existing.has(row.key) && row.amount === "" ? { ...row, amount: current.amount } : row;
        return { ...next, from: next.from.map(seed), to: next.to.map(seed) };
      }
      if (!isSimple(current) && isSimple(next)) {
        return { ...next, amount: next.to[0]?.amount ?? "" };
      }
      return next;
    });

  const commodity = props.commodities.find((candidate) => candidate.code === draft.currency);
  const scale = commodity?.scale ?? 2;
  // Only accounts that hold the schedule's currency can be in it, and those it has already.
  const choices = offeredAccounts(props.accounts, {
    commodity: commodity?.id ?? "",
    chosen: [...draft.from, ...draft.to].map((row) => row.account),
  });

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    const built = toInput(draft, scale, locale);
    if ("problem" in built) {
      const found = built.problem;
      setShownProblem(
        found.kind === "description"
          ? t("error.schedule.description_required")
          : found.kind === "account"
            ? t("error.schedule.splits_required")
            : found.kind === "amount"
              ? t("schedule.amount.invalid")
              : found.kind === "unbalanced"
                ? t("schedule.outBy", {
                    amount: commodity
                      ? formatAmount(canonical(found.by, scale), commodity, { locale }).text
                      : canonical(found.by, scale),
                  })
                : t("error.schedule.interval"),
      );
      return;
    }
    setShownProblem(null);
    setBusy(true);
    try {
      await engine.dispatch(
        draft.id
          ? { type: "editSchedule", id: draft.id, schedule: built.input }
          : { type: "createSchedule", ...built.input },
      );
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onSaved(t("schedule.saved", { description: built.input.description }));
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
    try {
      await engine.dispatch({ type: "deleteSchedule", id: draft.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onSaved(t("schedule.deleted", { description: draft.description }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    }
  }

  const simple = isSimple(draft);

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t(draft.id ? "schedule.title.edit" : "schedule.title.new")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("schedule.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <form id={formId} className="body schedule-form" onSubmit={save}>
        <div className="field">
          <label htmlFor={ids.description}>{t("schedule.description")}</label>
          <input
            id={ids.description}
            type="text"
            required
            // biome-ignore lint/a11y/noAutofocus: the drawer was opened to write this.
            autoFocus
            value={draft.description}
            onChange={(event) => change({ description: event.target.value })}
          />
        </div>

        <Side
          label={t("schedule.from")}
          add={t("schedule.addFrom")}
          rows={draft.from}
          simple={simple}
          choices={choices}
          onChange={(from) => setSide("from", from)}
        />
        <Side
          label={t("schedule.to")}
          add={t("schedule.addTo")}
          rows={draft.to}
          simple={simple}
          choices={choices}
          onChange={(to) => setSide("to", to)}
        />
        {simple && (
          <div className="field">
            <label htmlFor={ids.amount}>{t("schedule.amount")}</label>
            <input
              id={ids.amount}
              type="text"
              inputMode="decimal"
              className="schedule-amount"
              value={draft.amount}
              onChange={(event) => change({ amount: event.target.value })}
            />
          </div>
        )}

        <RepeatFields draft={draft} onDraft={setDraft} />
        <NextDates draft={draft} />

        <div className="schedule-pattern">
          <div className="field">
            <label htmlFor={ids.entry}>{t("schedule.entry")}</label>
            <select
              id={ids.entry}
              value={draft.entry}
              onChange={(event) => change({ entry: event.target.value as ScheduleDraft["entry"] })}
            >
              <option value="ask">{t("schedule.entry.ask")}</option>
              <option value="automatic">{t("schedule.entry.automatic")}</option>
            </select>
          </div>
          <div className="field">
            <label htmlFor={ids.daysAhead}>{t("schedule.daysAhead")}</label>
            <input
              id={ids.daysAhead}
              type="number"
              min={0}
              max={366}
              value={draft.daysAhead}
              onChange={(event) => change({ daysAhead: event.target.value })}
            />
          </div>
        </div>
        <label className="check">
          <input
            type="checkbox"
            checked={draft.enabled}
            onChange={(event) => change({ enabled: event.target.checked })}
          />
          <span>{t("schedule.enabled")}</span>
        </label>

        {shownProblem !== null && (
          <div className="banner banner-warning" role="alert">
            <Icon name="warning" />
            <span>{shownProblem}</span>
          </div>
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
          {t("schedule.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("schedule.cancel")}
        </button>
        {draft.id && (
          <button type="button" className="btn btn-danger" onClick={() => setConfirming(true)}>
            {t("schedule.delete")}
          </button>
        )}
      </footer>
      <ConfirmDialog
        isOpen={confirming}
        title={t("schedule.confirm.title")}
        body={t("schedule.confirm.body")}
        confirmLabel={t("schedule.delete")}
        cancelLabel={t("schedule.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setConfirming(false)}
      />
    </>
  );
}

/** One side of a schedule: the accounts money comes from, or goes to. */
function Side(props: {
  label: string;
  add: string;
  rows: DraftRow[];
  /** One account on each side, sharing one amount, so no amount per row. */
  simple: boolean;
  choices: readonly AccountView[];
  onChange: (rows: DraftRow[]) => void;
}) {
  const t = useT();
  const groupId = useId();
  const update = (key: string, patch: Partial<DraftRow>) =>
    props.onChange(props.rows.map((row) => (row.key === key ? { ...row, ...patch } : row)));
  return (
    // biome-ignore lint/a11y/useSemanticElements: a group of fields named by its heading.
    <div className="schedule-side" role="group" aria-labelledby={groupId}>
      <span id={groupId} className="label">
        {props.label}
      </span>
      {props.rows.map((row, index) => {
        const name = props.choices.find((choice) => choice.id === row.account)?.path ?? "";
        return (
          <div key={row.key} className="schedule-row">
            <select
              aria-label={`${props.label} ${index + 1}`}
              value={row.account}
              onChange={(event) => update(row.key, { account: event.target.value })}
            >
              <option value="" disabled>
                {t("schedule.account.none")}
              </option>
              {props.choices.map((choice) => (
                <option key={choice.id} value={choice.id}>
                  {choice.path}
                </option>
              ))}
            </select>
            {!props.simple && (
              <input
                type="text"
                inputMode="decimal"
                className="schedule-amount"
                aria-label={t("schedule.amountOf", { account: name || String(index + 1) })}
                value={row.amount}
                onChange={(event) => update(row.key, { amount: event.target.value })}
              />
            )}
            {props.rows.length > 1 && (
              <button
                type="button"
                className="btn btn-ghost btn-icon"
                aria-label={t("schedule.remove")}
                title={t("schedule.remove")}
                onClick={() => props.onChange(props.rows.filter((other) => other.key !== row.key))}
              >
                <Icon name="close" />
              </button>
            )}
          </div>
        );
      })}
      <button
        type="button"
        className="btn btn-ghost schedule-add"
        onClick={() => props.onChange([...props.rows, blankRow()])}
      >
        <Icon name="plus" />
        {props.add}
      </button>
    </div>
  );
}
