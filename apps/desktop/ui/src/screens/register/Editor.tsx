// Writing or changing a transaction in place, in the register's own rows.
//
// A transaction with one other account is a single line, as in GnuCash's basic ledger:
// this account's figure, and the account the money went to or came from. Anything else
// opens split by split, with a running check that the splits balance. Enter saves, Escape
// leaves, and every figure field takes a sum.

import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  type KeyboardEvent,
  type Ref,
  useCallback,
  useEffect,
  useId,
  useImperativeHandle,
  useRef,
  useState,
} from "react";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import type {
  AccountKind,
  AccountView,
  Command,
  CommodityView,
  ReconcileState,
  TransactionView,
} from "../../engine";
import { toEngineError } from "../../engine";
import { formatAmount } from "../../format/amount";
import { canonical, evaluateFigure, formatDate, today } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { AccountDrawer } from "../accounts/AccountDrawer";
import { likelyKind, nameIn } from "../accounts/account";
import { Combobox, PathChoice } from "./Combobox";
import { useDebounced } from "./data";
import {
  type Draft,
  type DraftSplit,
  draftFromView,
  exactAccount,
  expand,
  imbalance,
  isBlank,
  matchAccounts,
  type Problem,
  settleAccounts,
  toCommand,
  withTrailingBlank,
} from "./draft";
import { DateField } from "./fields";
import { COLUMN_NAMES } from "./kinds";

/** A field the register can put the cursor in when it opens an editor. */
export type FieldName = "date" | "number" | "description" | "account" | "debit" | "credit";

/** What an editor holds. It lives with the register, so scrolling never loses it. */
export interface EditorState {
  draft: Draft;
  /** Whether the person has changed anything since it opened. */
  touched: boolean;
}

export interface EditorHandle {
  /**
   * Saves the transaction if it was changed. Resolves true once there is nothing left
   * unsaved, false if something stopped it: the editor then says what.
   */
  commit: () => Promise<boolean>;
  focus: (field: FieldName) => void;
}

/** Why the editor cannot save yet: what the draft lacks, or what the engine said. */
type Shown = Problem | { kind: "date" } | { kind: "engine"; error: unknown };

export interface EditorProps {
  ref?: Ref<EditorHandle>;
  value: EditorState;
  onChange: (next: EditorState) => void;
  /** The register's account. */
  account: AccountView;
  /** The accounts a split can be in. */
  accounts: readonly AccountView[];
  /** The currency the transaction balances in. */
  currency: CommodityView;
  /** This account's split's state, for a transaction already in the book. */
  state: ReconcileState | null;
  locale: string;
  /** For the virtual list: which of its items this is, and where to report its height. */
  index: number;
  measureRef: (element: HTMLTableSectionElement | null) => void;
  /** Where the cursor starts when the editor opens. */
  autoFocus?: FieldName;
  /** Whether the register is of an account for what is owed, with its contact and open
   * columns, which the editor leaves empty. */
  business?: boolean;
  onSaved: (saved: { id: string; description: string; date: string; isNew: boolean }) => void;
  onCancel: () => void;
  onHistory?: () => void;
  onDelete?: () => void;
}

export function Editor(props: EditorProps) {
  const { value, account, accounts, currency, locale } = props;
  const { draft } = value;
  const t = useT();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problemId = useId();
  const fields = useRef(new Map<string, HTMLInputElement>());
  const [dateValid, setDateValid] = useState(true);
  const [problem, setProblem] = useState<Shown | null>(null);
  const [confirming, setConfirming] = useState<{ account: string } | null>(null);
  const [busy, setBusy] = useState(false);
  // An account the book has not got, wanted for a split, while its drawer is open.
  const [adding, setAdding] = useState<{
    split: string;
    typed: string;
    likely: AccountKind;
  } | null>(null);

  const isNew = draft.transactionId === undefined;
  const names = COLUMN_NAMES[account.kind];
  const [own, other] = draft.splits;

  // --- fields ------------------------------------------------------------------------

  const bind = (name: string) => (element: HTMLInputElement | null) => {
    if (element) {
      fields.current.set(name, element);
    } else {
      fields.current.delete(name);
    }
  };

  function fieldKey(field: FieldName): string {
    switch (field) {
      case "date":
      case "number":
      case "description":
        return field;
      case "account":
        return `account:${(draft.expanded ? own : other)?.key}`;
      case "debit":
      case "credit":
        return `${field}:${own?.key}`;
    }
  }

  // The editor's rows, so the whole of it can be brought into view, its actions included.
  const body = useRef<HTMLTableSectionElement | null>(null);
  const { measureRef } = props;
  const bodyRef = useCallback(
    (element: HTMLTableSectionElement | null) => {
      body.current = element;
      measureRef(element);
    },
    [measureRef],
  );

  function bringIntoView() {
    body.current?.scrollIntoView?.({ block: "nearest" });
  }

  function focusField(name: string) {
    const field = fields.current.get(name);
    if (field) {
      field.focus({ preventScroll: true });
      bringIntoView();
    }
  }

  // Only when the editor opens; after that the cursor is the person's.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs once, on opening.
  useEffect(() => {
    if (props.autoFocus) {
      focusField(fieldKey(props.autoFocus));
    }
  }, []);

  // Opening the splits makes the editor taller; keep all of it in view.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the splits open.
  useEffect(() => {
    if (draft.expanded) {
      bringIntoView();
    }
  }, [draft.expanded]);

  // --- changes -----------------------------------------------------------------------

  function change(next: Draft) {
    props.onChange({ draft: withTrailingBlank(next), touched: true });
    if (problem !== null && problem.kind !== "engine") {
      setProblem(null);
    }
  }

  function changeSplit(key: string, patch: Partial<DraftSplit>) {
    change({
      ...draft,
      splits: draft.splits.map((split) => (split.key === key ? { ...split, ...patch } : split)),
    });
  }

  /** A figure typed in one column empties the other: a split is a debit or a credit. */
  function typeFigure(key: string, column: "debit" | "credit", text: string) {
    if (text.trim() === "") {
      changeSplit(key, column === "debit" ? { debit: text } : { credit: text });
    } else {
      changeSplit(
        key,
        column === "debit" ? { debit: text, credit: "" } : { credit: text, debit: "" },
      );
    }
  }

  /**
   * Leaving a figure works it out: `12.50+3.20` becomes `15.70`, in the reader's marks.
   * A negative result moves to the other column, where it reads as a positive figure.
   */
  function leaveFigure(key: string, column: "debit" | "credit") {
    const split = draft.splits.find((candidate) => candidate.key === key);
    const text = split?.[column] ?? "";
    if (!split || text.trim() === "") {
      return;
    }
    const figure = evaluateFigure(text, currency.scale, locale);
    if (figure === null) {
      return;
    }
    const negative = figure.startsWith("-");
    const shown = formatAmount(negative ? figure.slice(1) : figure, currency, { locale }).magnitude;
    if (shown === text && !negative) {
      return;
    }
    const side = negative ? (column === "debit" ? "credit" : "debit") : column;
    const patch = side === "debit" ? { debit: shown, credit: "" } : { credit: shown, debit: "" };
    // Only how the figure reads has changed, not what it is.
    props.onChange({
      draft: {
        ...draft,
        splits: draft.splits.map((candidate) =>
          candidate.key === key ? { ...candidate, ...patch } : candidate,
        ),
      },
      touched: value.touched,
    });
  }

  function typeAccount(key: string, text: string) {
    changeSplit(key, { accountText: text, accountId: exactAccount(accounts, text)?.id ?? null });
  }

  function chooseAccount(key: string, chosen: AccountView) {
    changeSplit(key, { accountText: chosen.path, accountId: chosen.id });
  }

  /** Leaving an account field takes the account its text plainly names. */
  function settleAccount() {
    const settled = settleAccounts(draft, accounts);
    if (settled !== draft) {
      props.onChange({ draft: settled, touched: value.touched });
    }
  }

  function removeSplit(key: string) {
    change({ ...draft, splits: draft.splits.filter((split) => split.key !== key) });
  }

  function showSplits() {
    props.onChange({ draft: withTrailingBlank(expand(draft)), touched: value.touched });
  }

  function addSplit() {
    const next = withTrailingBlank(expand(draft));
    props.onChange({ draft: next, touched: value.touched });
    const last = next.splits[next.splits.length - 1];
    // The new row is drawn on the next frame; put the cursor in its account field then.
    requestAnimationFrame(() => focusField(`account:${last?.key}`));
  }

  // --- autocomplete ------------------------------------------------------------------

  // A new transaction offers the latest one with the description being typed, as
  // GnuCash's quickfill does. Choosing it copies its accounts and figures.
  const typed = useDebounced(isNew ? draft.description.trim() : "", 150);
  const suggestions = useQuery({
    queryKey: keys.suggest(account.id, typed),
    queryFn: () => engine.suggest({ text: typed, account: account.id, limit: 8 }),
    enabled: typed !== "",
    placeholderData: keepPreviousData,
  });
  const offered =
    isNew && draft.description.trim() !== "" ? (suggestions.data?.transactions ?? []) : [];

  function chooseSuggestion(view: TransactionView) {
    const filled = draftFromView(view, account.id, locale, { date: draft.date });
    change({ ...filled, number: draft.number });
  }

  // --- saving ------------------------------------------------------------------------

  function showProblem(shown: Shown) {
    setProblem(shown);
    if (shown.kind === "date") {
      focusField("date");
    } else if (shown.kind === "account") {
      focusField(`account:${shown.split}`);
    } else if (shown.kind === "amount") {
      const split = draft.splits.find((candidate) => candidate.key === shown.split);
      focusField(`${split && split.debit.trim() !== "" ? "debit" : "credit"}:${shown.split}`);
    } else if (shown.kind === "nothing") {
      focusField(`debit:${own?.key}`);
    }
  }

  async function save(confirmReconciled = false): Promise<boolean> {
    if (busy) {
      return false;
    }
    if (!dateValid) {
      showProblem({ kind: "date" });
      return false;
    }
    const settled = settleAccounts(draft, accounts);
    if (settled !== draft) {
      props.onChange({ draft: settled, touched: value.touched });
    }
    const result = toCommand(settled, { scale: currency.scale, locale, confirmReconciled });
    if ("problem" in result) {
      showProblem(result.problem);
      return false;
    }
    return send(result.command, settled);
  }

  async function send(command: Command, sent: Draft): Promise<boolean> {
    setBusy(true);
    try {
      const outcome = await engine.dispatch(command);
      // Wait for the register to have the change before the editor gives way to it.
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setProblem(null);
      const created = "id" in outcome.result ? outcome.result.id : null;
      const id = created ?? sent.transactionId ?? "";
      props.onSaved({ id, description: sent.description.trim(), date: sent.date, isNew });
      return true;
    } catch (error) {
      const failure = toEngineError(error);
      if (failure.code === "transaction.reconciled") {
        setConfirming({ account: failure.details.account ?? "" });
      } else {
        setProblem({ kind: "engine", error });
      }
      return false;
    } finally {
      setBusy(false);
    }
  }

  useImperativeHandle(props.ref, () => ({
    commit: async () => (value.touched ? save() : true),
    focus: (field) => focusField(fieldKey(field)),
  }));

  function onKeyDown(event: KeyboardEvent<HTMLTableSectionElement>) {
    // A list that is open has already used the key. A drawer or a question opened from here has
    // keys of its own: they come by this way too, though it is drawn elsewhere.
    const here = event.target instanceof Node && event.currentTarget.contains(event.target);
    if (event.defaultPrevented || !here) {
      return;
    }
    if (event.key === "Enter" && event.target instanceof HTMLInputElement) {
      event.preventDefault();
      void save();
    } else if (event.key === "Escape") {
      event.preventDefault();
      props.onCancel();
    }
  }

  // --- what it says ------------------------------------------------------------------

  const problemText = problem === null ? null : describeProblem(problem);

  function describeProblem(shown: Shown): string {
    switch (shown.kind) {
      case "amount":
        return t("editor.problem.amount");
      case "account":
        return t("editor.problem.account");
      case "unbalanced":
        return t("editor.problem.unbalanced", {
          amount: formatAmount(shown.by, currency, { locale }).magnitude,
        });
      case "nothing":
        return t("editor.problem.nothing");
      case "date":
        return t("editor.problem.date", { example: formatDate(today(), locale) });
      case "engine":
        return describeError(t, shown.error);
    }
  }

  const describedBy = (name: string): string | undefined => {
    if (problem === null) {
      return undefined;
    }
    const at =
      problem.kind === "account"
        ? `account:${problem.split}`
        : problem.kind === "amount"
          ? `figure:${problem.split}`
          : problem.kind === "date"
            ? "date"
            : null;
    return at === name ? problemId : undefined;
  };

  const balance = draft.expanded ? imbalance(draft, currency.scale, locale) : null;
  const options = (split: DraftSplit) => matchAccounts(accounts, split.accountText);

  /** The type an account not in the book yet probably has, from which way the money goes. On one
   * line the figure is this account's own; split by split, it is the other's. */
  function likelyFor(split: DraftSplit): AccountKind {
    const comesIn = draft.expanded ? split.credit : (own?.debit ?? "");
    return likelyKind(account.kind, comesIn.trim() !== "");
  }

  function accountField(split: DraftSplit) {
    const name = nameIn(split.accountText);
    return (
      <Combobox
        label={t("editor.account")}
        listLabel={t("editor.accounts")}
        value={split.accountText}
        onType={(text) => typeAccount(split.key, text)}
        options={options(split)}
        optionKey={(option) => option.id}
        renderOption={(option) => <PathChoice path={option.path} />}
        onChoose={(option) => chooseAccount(split.key, option)}
        adding={
          name === ""
            ? undefined
            : {
                label: t("accounts.addNamed", { name }),
                onAdd: () =>
                  setAdding({
                    split: split.key,
                    typed: split.accountText,
                    likely: likelyFor(split),
                  }),
              }
        }
        onSettle={settleAccount}
        invalid={problem?.kind === "account" && problem.split === split.key ? true : undefined}
        describedBy={describedBy(`account:${split.key}`)}
        inputRef={bind(`account:${split.key}`)}
      />
    );
  }

  function figureField(split: DraftSplit, column: "debit" | "credit") {
    const unreadable =
      split[column].trim() !== "" && evaluateFigure(split[column], currency.scale, locale) === null;
    return (
      <input
        ref={bind(`${column}:${split.key}`)}
        type="text"
        inputMode="decimal"
        className="cell-input num"
        aria-label={t(names[column])}
        aria-invalid={unreadable || undefined}
        aria-describedby={describedBy(`figure:${split.key}`)}
        autoComplete="off"
        spellCheck={false}
        value={split[column]}
        onChange={(event) => typeFigure(split.key, column, event.target.value)}
        onBlur={() => leaveFigure(split.key, column)}
      />
    );
  }

  return (
    <tbody
      ref={bodyRef}
      data-index={props.index}
      // A new line nobody has started on keeps its buttons out of the way until the
      // cursor is in it.
      className={isNew && !value.touched && problem === null ? "editor editor-idle" : "editor"}
      onKeyDown={onKeyDown}
      aria-busy={busy || undefined}
    >
      <tr className="editor-row" aria-rowindex={props.index + 2}>
        <td>
          <DateField
            label={t("editor.date")}
            initial={draft.date}
            locale={locale}
            onChange={(date) => change({ ...draft, date })}
            onValidity={setDateValid}
            describedBy={describedBy("date")}
            inputRef={bind("date")}
          />
        </td>
        <td>
          <input
            ref={bind("number")}
            type="text"
            className="cell-input"
            aria-label={t("editor.number")}
            autoComplete="off"
            value={draft.number}
            onChange={(event) => change({ ...draft, number: event.target.value })}
          />
        </td>
        <td colSpan={draft.expanded ? 2 : 1}>
          {isNew ? (
            <Combobox
              label={t("editor.description")}
              listLabel={t("editor.suggestions")}
              value={draft.description}
              onType={(text) => change({ ...draft, description: text })}
              options={offered}
              optionKey={(view) => view.id}
              renderOption={(view) => (
                <Suggestion view={view} accountId={account.id} locale={locale} />
              )}
              onChoose={chooseSuggestion}
              inputRef={bind("description")}
            />
          ) : (
            <input
              ref={bind("description")}
              type="text"
              className="cell-input"
              aria-label={t("editor.description")}
              autoComplete="off"
              value={draft.description}
              onChange={(event) => change({ ...draft, description: event.target.value })}
            />
          )}
        </td>
        {props.business && <td />}
        {!draft.expanded && <td>{other && accountField(other)}</td>}
        <td className="editor-state">{props.state && <StateMark state={props.state} />}</td>
        <td>{!draft.expanded && own && figureField(own, "debit")}</td>
        <td>{!draft.expanded && own && figureField(own, "credit")}</td>
        {props.business && <td />}
        <td />
      </tr>

      {draft.expanded &&
        draft.splits.map((split) => (
          <tr key={split.key} className="editor-split">
            <td colSpan={props.business ? 4 : 3}>
              <input
                ref={bind(`memo:${split.key}`)}
                type="text"
                className="cell-input"
                aria-label={t("editor.memo")}
                placeholder={t("editor.memo")}
                autoComplete="off"
                value={split.memo}
                onChange={(event) => changeSplit(split.key, { memo: event.target.value })}
              />
            </td>
            <td>{accountField(split)}</td>
            <td />
            <td>{figureField(split, "debit")}</td>
            <td>{figureField(split, "credit")}</td>
            {props.business && <td />}
            <td className="editor-remove">
              {!isBlank(split) && (
                <button
                  type="button"
                  className="btn btn-ghost btn-icon"
                  aria-label={t("editor.removeSplit")}
                  onClick={() => removeSplit(split.key)}
                >
                  <Icon name="close" />
                </button>
              )}
            </td>
          </tr>
        ))}

      <tr className="editor-actions">
        <td colSpan={props.business ? 10 : 8}>
          <div className="editor-bar">
            {draft.expanded ? (
              <button type="button" className="btn" onClick={addSplit}>
                <Icon name="plus" />
                {t("editor.addSplit")}
              </button>
            ) : (
              <button type="button" className="btn" onClick={showSplits}>
                <Icon name="split" />
                {t("editor.splits")}
              </button>
            )}
            {props.onHistory && (
              <button type="button" className="btn btn-ghost" onClick={props.onHistory}>
                <Icon name="history" />
                {t("editor.history")}
              </button>
            )}
            {props.onDelete && (
              <button type="button" className="btn btn-ghost" onClick={props.onDelete}>
                <Icon name="trash" />
                {t("editor.delete")}
              </button>
            )}
            <span className="grow" />
            {problemText !== null ? (
              <span id={problemId} className="status status-negative" role="alert">
                <Icon name="error" size={18} />
                {problemText}
              </span>
            ) : balance === 0n ? (
              <span className="status status-positive">
                <Icon name="check" size={18} />
                {t("editor.balanced")}
              </span>
            ) : balance !== null ? (
              <span className="status status-warning">
                <Icon name="warning" size={18} />
                {t("editor.outOfBalance", {
                  amount: formatAmount(
                    canonical(balance < 0n ? -balance : balance, currency.scale),
                    currency,
                    { locale },
                  ).magnitude,
                })}
              </span>
            ) : null}
            <button type="button" className="btn" onClick={props.onCancel}>
              {t("editor.cancel")}
            </button>
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy}
              onClick={() => void save()}
            >
              {t("editor.save")}
            </button>
          </div>
          {confirming && (
            <ConfirmDialog
              isOpen
              title={t("confirm.reconciled.title")}
              body={t("confirm.reconciled.body", { account: confirming.account })}
              confirmLabel={t("confirm.reconciled.change")}
              cancelLabel={t("confirm.cancel")}
              onConfirm={() => {
                setConfirming(null);
                void save(true);
              }}
              onCancel={() => setConfirming(null)}
            />
          )}
          <AccountDrawer
            target={adding}
            onClose={() => setAdding(null)}
            onDone={(_said, { made }) => {
              if (made && adding) {
                chooseAccount(adding.split, made);
              }
            }}
          />
        </td>
      </tr>
    </tbody>
  );
}

/** A suggestion from an earlier transaction: its words, and where its money went. */
function Suggestion(props: { view: TransactionView; accountId: string; locale: string }) {
  const { view } = props;
  const own = view.splits.find((split) => split.accountId === props.accountId);
  const others = view.splits.filter((split) => split !== own);
  const where = others.length === 1 ? others[0]?.accountPath : null;
  const amount = own
    ? formatAmount(own.quantity, own.commodity, { locale: props.locale }).text
    : "";
  return (
    <span className="suggestion">
      <span>{view.description}</span>
      <span className="muted">{where ? `${where} · ${amount}` : amount}</span>
    </span>
  );
}

/** A split's state as an icon and a word. Not cleared shows nothing. */
export function StateMark({ state }: { state: ReconcileState }) {
  const t = useT();
  if (state === "unreconciled") {
    return null;
  }
  return (
    <span className="state-mark">
      <Icon name={state === "reconciled" ? "checkCircle" : "check"} size={18} />
      {t(state === "reconciled" ? "register.state.reconciled" : "register.state.cleared")}
    </span>
  );
}
