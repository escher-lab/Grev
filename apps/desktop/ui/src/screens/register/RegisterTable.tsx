// The register's rows: every transaction in the account, oldest at the top, and at the
// bottom the line for a new one, as in GnuCash. Only the rows on screen are drawn, so a
// book of 100,000 transactions scrolls as easily as one of ten. What a transaction says, who it
// is with and where its money went are shown in full, so a row takes as many lines as they need.
//
// The keyboard does everything. Up and down move between transactions, Enter edits one,
// Space marks it cleared, Delete deletes it and H shows its history.

import { useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import {
  type CSSProperties,
  type KeyboardEvent,
  type MouseEvent,
  memo,
  type ReactNode,
  type Ref,
  useCallback,
  useId,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { keys, useEngine, useProblems } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { useGrowingRows } from "../../components/useGrowingRows";
import { useNextPlace } from "../../components/useNextPlace";
import { WithPath } from "../../components/Words";
import type {
  AccountView,
  CommodityView,
  ReconcileState,
  RegisterRow,
  RegisterView,
} from "../../engine";
import { toEngineError } from "../../engine";
import { formatAmount, formatDecimal, readerLocale } from "../../format/amount";
import { formatDate, today } from "../../format/entry";
import { type Translate, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";
import { tradeWord } from "../investments/TradeDrawer";
import { ALONE, type RegisterScope, useRegisterRows } from "./data";
import { draftFromView, emptyDraft } from "./draft";
import { Editor, type EditorHandle, type EditorState, type FieldName, StateMark } from "./Editor";
import { COLUMN_NAMES, holdsMoney, isLongNumber } from "./kinds";

export interface RegisterTableHandle {
  /** Brings the line for a new transaction into view and puts the cursor in it. */
  startNew: () => void;
}

interface OpenEdit {
  id: string;
  index: number;
  value: EditorState;
  currency: CommodityView;
  state: ReconcileState;
  focus: FieldName;
  /** The accounts it was in when it was opened: it can stay in them, closed or not. */
  had: readonly string[];
}

export function RegisterTable(props: {
  ref?: Ref<RegisterTableHandle>;
  view: RegisterView;
  /** The filter `view` was made with. */
  filter: string;
  /** Whether the accounts below come too, and which others the transactions must touch. */
  scope?: RegisterScope;
  /** Every account in the book. */
  accounts: readonly AccountView[];
  onAnnounce: (text: string) => void;
  onShowTransaction: (id: string) => void;
  /** For an account holding a security: opens a trade, to change it. */
  onOpenTrade?: (id: string) => void;
}) {
  const { view, filter } = props;
  const account = view.account;
  const t = useT();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const locale = readerLocale();
  const keysId = useId();
  const names = COLUMN_NAMES[account.kind];
  const money = holdsMoney(account.kind);
  // With the accounts below it, each row is that account's own and is changed in its own
  // register: here a row opens in full, and nothing new is entered.
  const sub = view.subaccounts;
  const scope = props.scope ?? ALONE;
  // An account holding a security shows its trades: shares, price and value, and the shares
  // held after each. Trades are entered and changed in the trade drawer, not in the row.
  const trading = account.commodity.kind !== "currency" && !sub;
  // Opened from a converted figure, each row is shown in the report's currency too, and a row
  // opens in full rather than being changed in place.
  const shownIn = view.converted?.currency ?? null;
  const fixed = sub || shownIn !== null;
  // An account for what is owed shows who each row is with, and what is still open on it.
  const business = view.business && !trading;
  const columns = (trading ? 8 : sub ? 9 : 8) + (shownIn ? 1 : 0) + (business ? 2 : 0);

  const offered = useMemo(() => offeredAccounts(props.accounts), [props.accounts]);
  const dataCount = view.matchCount;
  // A placeholder only groups other accounts, and a closed account takes nothing new, so nothing
  // is entered in their registers.
  const entryIndex = account.placeholder || account.hidden || fixed || trading ? null : dataCount;
  const count = dataCount + (entryIndex === null ? 0 : 1);

  // --- what is open, and where the cursor is -----------------------------------------

  const [active, setActive] = useState<number | null>(null);
  const activeIndex =
    dataCount === 0 ? null : Math.min(Math.max(active ?? dataCount - 1, 0), dataCount - 1);

  const [entry, setEntry] = useState<{ generation: number; value: EditorState; focus?: FieldName }>(
    () => ({ generation: 0, value: { draft: emptyDraft(account, today()), touched: false } }),
  );
  const [edit, setEdit] = useState<OpenEdit | null>(null);
  const editIndex = edit !== null && edit.index < dataCount ? edit.index : null;
  const had = edit?.had;
  const offeredToEdit = useMemo(
    () => (had ? offeredAccounts(props.accounts, { chosen: had }) : offered),
    [props.accounts, offered, had],
  );
  const entryRef = useRef<EditorHandle>(null);
  const editRef = useRef<EditorHandle>(null);
  const [confirmDelete, setConfirmDelete] = useState<{
    id: string;
    description: string;
    account: string;
  } | null>(null);

  // --- the virtual list --------------------------------------------------------------

  const scrollRef = useRef<HTMLDivElement>(null);
  const headRef = useRef<HTMLTableSectionElement>(null);
  // An editor's height is its own, and a fresh one is measured afresh.
  const entryKey = `entry-${entry.generation}`;
  const editKey = `edit-${edit?.id ?? ""}`;
  const getItemKey = useCallback(
    (index: number) => (index === entryIndex ? entryKey : index === editIndex ? editKey : index),
    [entryIndex, editIndex, entryKey, editKey],
  );

  // The line being typed in, the transaction being changed and the row with the cursor
  // stay drawn even when scrolled out of sight, so nothing typed and no focus is lost.
  const rows = useGrowingRows<HTMLTableSectionElement>({
    count,
    scrollRef,
    headRef,
    kept: [entryIndex, editIndex, activeIndex],
    getItemKey,
    minds: (index) => index === entryIndex || index === editIndex,
  });
  const { virtualizer, headHeight } = rows;

  // The latest transactions are at the bottom, so the register opens there, and opens
  // there again when the filter changes.
  // biome-ignore lint/correctness/useExhaustiveDependencies: on opening and on a new filter.
  useLayoutEffect(() => {
    if (count > 0) {
      rows.show(count - 1, "end");
    }
  }, [filter, headHeight]);

  // After a new transaction is saved, the line for the next one stays in view.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when a line is saved.
  useLayoutEffect(() => {
    if (entry.generation > 0 && entryIndex !== null) {
      rows.show(entryIndex);
    }
  }, [entry.generation]);

  // A trade is entered in its drawer, not on a line here; once one is saved, the list
  // follows it to the bottom, where the latest are.
  const counted = useRef(dataCount);
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the count grows.
  useLayoutEffect(() => {
    if (trading && dataCount > counted.current && counted.current > 0) {
      rows.show(dataCount - 1, "end");
    }
    counted.current = dataCount;
  }, [dataCount]);

  const items = virtualizer.getVirtualItems();
  const rowAt = useRegisterRows(
    account.id,
    filter,
    items.filter((item) => item.index < dataCount).map((item) => item.index),
    dataCount,
    scope,
  );

  // A document's number needs a wider column than a cheque's. The column widens when the first
  // such number comes, and stays so while this register is open.
  const [longNumbers, setLongNumbers] = useState(false);
  if (!longNumbers && items.some((item) => isLongNumber(rowAt(item.index)?.number))) {
    setLongNumbers(true);
  }

  // --- moving the cursor --------------------------------------------------------------

  function focusRow(index: number) {
    const next = Math.min(Math.max(index, 0), dataCount - 1);
    if (next < 0) {
      return;
    }
    setActive(next);
    rows.goTo(next);
  }

  function move(index: number) {
    if (entryIndex !== null && index >= dataCount) {
      rows.show(entryIndex);
      entryRef.current?.focus("date");
      return;
    }
    focusRow(index);
  }

  // The row with the cursor goes as the last transaction is deleted, or undone. The one before it is
  // then the last, and with none left there is the line for a new one.
  const nextPlace = useNextPlace(() => {
    if (activeIndex === null && entryIndex === null) {
      return false;
    }
    move(activeIndex ?? dataCount);
    return true;
  });

  useImperativeHandle(props.ref, () => ({
    startNew: () => {
      if (entryIndex === null) {
        return;
      }
      rows.show(entryIndex);
      entryRef.current?.focus("date");
    },
  }));

  // --- acting on a transaction --------------------------------------------------------

  /** Saves a changed edit and closes it. False if it could not be saved. */
  async function leaveEdit(): Promise<boolean> {
    if (edit === null) {
      return true;
    }
    const saved = (await editRef.current?.commit()) ?? true;
    if (saved) {
      setEdit(null);
    }
    return saved;
  }

  async function openEditor(index: number, row: RegisterRow, focus: FieldName) {
    if (edit?.id === row.transactionId) {
      editRef.current?.focus(focus);
      return;
    }
    if (!(await leaveEdit())) {
      return;
    }
    if (trading) {
      setActive(index);
      // A trade entered as one opens as a trade; one only marked opens as a transaction.
      if (row.trade !== null && !row.marked && props.onOpenTrade) {
        props.onOpenTrade(row.transactionId);
      } else {
        props.onShowTransaction(row.transactionId);
      }
      return;
    }
    if (!row.simple || fixed || row.held !== null) {
      // Money moving between currencies is shown, not edited, until investments arrive; and a
      // transaction a posted document holds changes only through the document.
      props.onShowTransaction(row.transactionId);
      return;
    }
    try {
      const found = await engine.transaction(row.transactionId);
      setActive(index);
      setEdit({
        id: found.id,
        index,
        currency: found.currency,
        state: row.state,
        focus,
        had: found.splits.map((split) => split.accountId),
        value: { draft: draftFromView(found, account.id, locale), touched: false },
      });
    } catch (error) {
      problems.report(error);
    }
  }

  async function toggleCleared(row: RegisterRow) {
    if (row.state === "reconciled") {
      return;
    }
    const cleared = row.state === "unreconciled";
    try {
      await engine.dispatch({
        type: "setCleared",
        transaction: row.transactionId,
        // With the accounts below, the row is its own account's.
        account: row.account?.id ?? account.id,
        cleared,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onAnnounce(
        t(cleared ? "register.announce.cleared" : "register.announce.uncleared", {
          description: row.description,
        }),
      );
    } catch (error) {
      problems.report(error);
    }
  }

  async function remove(target: { id: string; description: string }, confirmReconciled = false) {
    try {
      await engine.dispatch({ type: "deleteTransaction", id: target.id, confirmReconciled });
      if (edit?.id === target.id) {
        setEdit(null);
      }
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onAnnounce(t("register.deleted", { description: target.description }));
    } catch (error) {
      const failure = toEngineError(error);
      if (failure.code === "transaction.reconciled") {
        setConfirmDelete({ ...target, account: failure.details.account ?? "" });
      } else {
        problems.report(error);
      }
    }
  }

  // --- the keyboard and the mouse -----------------------------------------------------

  function rowFromEvent(target: EventTarget): { index: number; row?: RegisterRow } | null {
    if (!(target instanceof Element)) {
      return null;
    }
    const element = target.closest<HTMLElement>("tr[data-row-index]");
    if (!element) {
      return null;
    }
    const index = Number(element.dataset.rowIndex);
    return { index, row: rowAt(index) };
  }

  function onKeyDown(event: KeyboardEvent<HTMLTableElement>) {
    // Keys typed into an editor are the editor's.
    if (!(event.target instanceof HTMLTableRowElement)) {
      return;
    }
    const found = rowFromEvent(event.target);
    if (!found || event.altKey || event.ctrlKey || event.metaKey) {
      return;
    }
    const { index, row } = found;
    switch (event.key) {
      case "ArrowDown":
        move(index + 1);
        break;
      case "ArrowUp":
        move(index - 1);
        break;
      case "PageDown":
        move(rows.screenfulFrom(index, 1));
        break;
      case "PageUp":
        move(rows.screenfulFrom(index, -1));
        break;
      case "Home":
        move(0);
        break;
      case "End":
        move(dataCount - 1);
        break;
      case "Enter":
      case "F2":
        if (row) {
          void openEditor(index, row, "date");
        }
        break;
      case " ":
        if (row) {
          void toggleCleared(row);
        }
        break;
      case "Delete":
        if (row) {
          void remove({ id: row.transactionId, description: row.description });
        }
        break;
      case "h":
      case "H":
        if (row) {
          props.onShowTransaction(row.transactionId);
        }
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  function onClick(event: MouseEvent<HTMLTableElement>) {
    const found = rowFromEvent(event.target);
    if (!found) {
      return;
    }
    const toggle =
      event.target instanceof Element && event.target.closest("[data-action='toggle']") !== null;
    if (toggle && found.row) {
      void toggleCleared(found.row);
      return;
    }
    setActive(found.index);
    rows.hold(found.index);
    // Choosing another transaction saves the one being changed, as moving off it does
    // in GnuCash.
    void leaveEdit();
  }

  function onDoubleClick(event: MouseEvent<HTMLTableElement>) {
    if (!(event.target instanceof Element) || event.target.closest("[data-action]")) {
      return;
    }
    const found = rowFromEvent(event.target);
    const cell = event.target.closest<HTMLElement>("td[data-field]");
    if (found?.row) {
      void openEditor(found.index, found.row, (cell?.dataset.field as FieldName) ?? "description");
    }
  }

  // --- drawing ---------------------------------------------------------------------------

  function renderItem(index: number, key: string | number | bigint): ReactNode {
    if (index === entryIndex) {
      return (
        <Editor
          key={String(key)}
          ref={entryRef}
          value={entry.value}
          onChange={(value) => setEntry((current) => ({ ...current, value }))}
          account={account}
          accounts={offered}
          currency={account.commodity}
          state={null}
          locale={locale}
          index={index}
          measureRef={virtualizer.measureElement}
          business={business}
          {...(entry.focus ? { autoFocus: entry.focus } : {})}
          onSaved={(saved) => {
            setEntry((current) => ({
              generation: current.generation + 1,
              value: { draft: emptyDraft(account, saved.date), touched: false },
              // The date is kept for the next one, so the description is next to type.
              focus: "description",
            }));
            props.onAnnounce(t("register.saved", { description: saved.description }));
          }}
          onCancel={() => {
            if (entry.value.touched) {
              setEntry((current) => ({
                generation: current.generation + 1,
                value: { draft: emptyDraft(account, current.value.draft.date), touched: false },
                focus: "date",
              }));
            } else if (dataCount > 0) {
              focusRow(dataCount - 1);
            }
          }}
        />
      );
    }
    if (index === editIndex && edit !== null) {
      const closeAndReturn = () => {
        const inside =
          document.activeElement === document.body ||
          document.activeElement?.closest("tbody.editor") !== null;
        setEdit(null);
        if (inside) {
          focusRow(edit.index);
        }
      };
      return (
        <Editor
          key={String(key)}
          ref={editRef}
          value={edit.value}
          onChange={(value) => setEdit((current) => current && { ...current, value })}
          account={account}
          accounts={offeredToEdit}
          currency={edit.currency}
          state={edit.state}
          locale={locale}
          index={index}
          measureRef={virtualizer.measureElement}
          business={business}
          autoFocus={edit.focus}
          onSaved={(saved) => {
            closeAndReturn();
            props.onAnnounce(t("register.saved", { description: saved.description }));
          }}
          onCancel={closeAndReturn}
          onHistory={() => props.onShowTransaction(edit.id)}
          onDelete={() => void remove({ id: edit.id, description: edit.value.draft.description })}
        />
      );
    }
    if (trading) {
      return (
        <TradeRowBody
          key={String(key)}
          index={index}
          row={rowAt(index)}
          selected={index === activeIndex}
          commodity={account.commodity}
          shownIn={shownIn}
          locale={locale}
          columns={columns}
          measureRef={virtualizer.measureElement}
        />
      );
    }
    return (
      <RowBody
        key={String(key)}
        index={index}
        row={rowAt(index)}
        selected={index === activeIndex}
        commodity={account.commodity}
        shownIn={shownIn}
        money={money}
        business={business}
        locale={locale}
        columns={columns}
        root={sub ? account.path : null}
        measureRef={virtualizer.measureElement}
      />
    );
  }

  // Rows not drawn are stood in for by empty space of the same height, so the scroll bar
  // is true to the whole list.
  const bodies: ReactNode[] = [];
  let reached = headHeight;
  for (const item of items) {
    if (item.start > reached) {
      bodies.push(
        <Spacer key={`gap-${item.index}`} height={item.start - reached} columns={columns} />,
      );
    }
    bodies.push(renderItem(item.index, item.key));
    reached = item.end;
  }
  const rest = virtualizer.getTotalSize() + headHeight - reached;
  if (rest > 0) {
    bodies.push(<Spacer key="rest" height={rest} columns={columns} />);
  }

  return (
    <div className="register-scroll" ref={scrollRef} data-scroll-root="">
      <table
        ref={nextPlace}
        className={
          trading
            ? "table register-table register-trading"
            : business
              ? "table register-table register-business"
              : longNumbers
                ? "table register-table register-numbers"
                : "table register-table"
        }
        // How many columns hold words, and how many figures: from them follows how narrow it may be.
        style={
          {
            "--words": 2 + (sub ? 1 : 0) + (business ? 1 : 0),
            "--figures": (trading ? 1 : 2) + (shownIn ? 1 : 0) + (business ? 1 : 0),
          } as CSSProperties
        }
        // A real table keeps its rows and column headings for assistive technology; the
        // grid role adds that its rows are moved between and acted on with the keyboard,
        // as in the WAI-ARIA data grid pattern.
        // biome-ignore lint/a11y/noNoninteractiveElementToInteractiveRole: an ARIA data grid.
        role="grid"
        aria-label={t("register.table.caption", { account: account.name })}
        aria-describedby={keysId}
        aria-rowcount={count + 1}
        onKeyDown={onKeyDown}
        onClick={onClick}
        onDoubleClick={onDoubleClick}
      >
        {trading ? (
          <colgroup>
            <col className="col-date" />
            <col className="col-trade" />
            <col className="col-description" />
            <col className="col-status" />
            <col className="col-shares" />
            <col className="col-figure" />
            <col className="col-value" />
            {shownIn && <col className="col-figure" />}
            <col className="col-balance" />
          </colgroup>
        ) : (
          <colgroup>
            <col className="col-date" />
            <col className="col-number" />
            <col className="col-description" />
            {business && <col className="col-contact" />}
            {sub && <col className="col-account" />}
            <col className="col-account" />
            <col className="col-status" />
            <col className="col-figure" />
            <col className="col-figure" />
            {shownIn && <col className="col-figure" />}
            {business && <col className="col-figure" />}
            <col className="col-balance" />
          </colgroup>
        )}
        <thead ref={headRef}>
          {trading ? (
            <tr aria-rowindex={1}>
              <th scope="col">{t("register.column.date")}</th>
              <th scope="col">{t("register.column.trade")}</th>
              <th scope="col">{t("register.column.description")}</th>
              <th scope="col">{t("register.column.status")}</th>
              <th scope="col" className="num">
                {t("register.column.shares")}
              </th>
              <th scope="col" className="num">
                {t("register.column.price")}
              </th>
              <th scope="col" className="num">
                {t("register.column.value")}
              </th>
              {shownIn && (
                <th scope="col" className="num">
                  {t("register.column.in", { code: shownIn.code })}
                </th>
              )}
              <th scope="col" className="num">
                {t("register.column.held")}
              </th>
            </tr>
          ) : (
            <tr aria-rowindex={1}>
              <th scope="col">{t("register.column.date")}</th>
              <th scope="col">{t("register.column.number")}</th>
              <th scope="col">{t("register.column.description")}</th>
              {business && <th scope="col">{t("register.column.with")}</th>}
              {sub && <th scope="col">{t("register.column.own")}</th>}
              <th scope="col">{t("register.column.account")}</th>
              <th scope="col">{t("register.column.status")}</th>
              <th scope="col" className="num">
                {t(names.debit)}
              </th>
              <th scope="col" className="num">
                {t(names.credit)}
              </th>
              {shownIn && (
                <th scope="col" className="num">
                  {t("register.column.in", { code: shownIn.code })}
                </th>
              )}
              {business && (
                <th scope="col" className="num">
                  {t("register.column.open")}
                </th>
              )}
              <th scope="col" className="num">
                {t("register.column.balance")}
              </th>
            </tr>
          )}
        </thead>
        {dataCount === 0 && (
          <tbody>
            <tr>
              <td colSpan={columns} className="register-empty">
                {filter ? (
                  <>
                    <strong>{t("register.noMatch.title")}</strong> {t("register.noMatch.body")}
                  </>
                ) : (
                  <>
                    <strong>{t("register.empty.title")}</strong>{" "}
                    {entryIndex !== null && t("register.empty.body")}
                  </>
                )}
              </td>
            </tr>
          </tbody>
        )}
        {bodies}
      </table>
      <p id={keysId} className="sr-only">
        {t("register.keys")}
      </p>
      {confirmDelete && (
        <ConfirmDialog
          isOpen
          title={t("confirm.reconciled.title")}
          body={t("confirm.reconciled.body", { account: confirmDelete.account })}
          confirmLabel={t("confirm.reconciled.delete")}
          cancelLabel={t("confirm.cancel")}
          onConfirm={() => {
            const target = confirmDelete;
            setConfirmDelete(null);
            void remove(target, true);
          }}
          onCancel={() => setConfirmDelete(null)}
        />
      )}
    </div>
  );
}

/** Empty space standing in for rows that are not drawn. */
function Spacer({ height, columns }: { height: number; columns: number }) {
  return (
    <tbody className="register-spacer" aria-hidden="true">
      <tr style={{ height }}>
        <td colSpan={columns} />
      </tr>
    </tbody>
  );
}

/**
 * One transaction, as a row. Drawn again only when its own data or its selection
 * changes, not on every frame of a scroll.
 */
const RowBody = memo(function RowBody(props: {
  index: number;
  row: RegisterRow | undefined;
  selected: boolean;
  commodity: CommodityView;
  /** The currency each row is shown in too, where a converted figure opened them. */
  shownIn: CommodityView | null;
  money: boolean;
  /** Whether the account is for what is owed: each row then says who it is with. */
  business: boolean;
  locale: string;
  columns: number;
  /** With the accounts below shown, the path of the account above them all. */
  root: string | null;
  measureRef: (element: HTMLTableSectionElement | null) => void;
}) {
  const t = useT();
  const { row, index, locale } = props;
  // A row of an account below in another commodity shows its amount in that commodity.
  const commodity = row?.commodity ?? props.commodity;
  const rowProps = {
    "data-row-index": index,
    "aria-rowindex": index + 2,
    "aria-selected": props.selected,
    tabIndex: props.selected ? 0 : -1,
  };

  if (!row) {
    return (
      <tbody ref={props.measureRef} data-index={index}>
        <tr className="register-row" aria-busy="true" {...rowProps}>
          <td colSpan={props.columns} className="muted">
            {t("register.loadingRow")}
          </td>
        </tr>
      </tbody>
    );
  }

  const shown = formatAmount(row.amount, commodity, { locale });
  const zero = /^-?0*\.?0*$/.test(row.amount);
  return (
    <tbody ref={props.measureRef} data-index={index}>
      <tr className="register-row" {...rowProps}>
        <td data-field="date">{formatDate(row.date, locale)}</td>
        <td data-field="number" className="register-text">
          <div className="row-words">{row.number}</div>
        </td>
        <td data-field="description" className="register-text">
          <Description row={row} />
        </td>
        {props.business && (
          <td className="register-text">
            {row.contact ? (
              // The grid keeps one stop for the Tab key; the contact is chosen, and reached by
              // keyboard, in the transaction's drawer.
              <div className="row-words">
                <Link to="/business/contact/$id" params={{ id: row.contact }} tabIndex={-1}>
                  {row.contactName}
                </Link>
              </div>
            ) : null}
          </td>
        )}
        {props.root !== null && (
          <td className="register-text">
            {row.account ? (
              <div className="row-words">
                <WithPath text={ownName(row.account.path, props.root)} />
              </div>
            ) : null}
          </td>
        )}
        <td data-field="account" className="register-text">
          <div className="row-words">
            <OtherSide row={row} t={t} />
          </div>
        </td>
        <td className="register-state">
          <StateCell state={row.state} />
        </td>
        <td data-field="debit" className="num">
          {!zero && !shown.negative && shown.magnitude}
        </td>
        <td data-field="credit" className={props.money ? "num neg" : "num"}>
          {!zero && shown.negative && shown.magnitude}
        </td>
        {props.shownIn && (
          <td className="num">
            <Converted row={row} currency={props.shownIn} />
          </td>
        )}
        {props.business && (
          <td className="num">
            {row.open !== null && !/^-?0*\.?0*$/.test(row.open) && (
              <Figure amount={row.open} commodity={commodity} />
            )}
          </td>
        )}
        <td className="num">
          <Figure amount={row.balance} commodity={props.commodity} />
        </td>
      </tr>
    </tbody>
  );
});

/**
 * One transaction of an account holding a security: the kind of trade, the shares it moved,
 * at what price, what they were worth in the trade's currency, and the shares held after.
 */
const TradeRowBody = memo(function TradeRowBody(props: {
  index: number;
  row: RegisterRow | undefined;
  selected: boolean;
  commodity: CommodityView;
  /** The currency each row is shown in too, where a converted figure opened them. */
  shownIn: CommodityView | null;
  locale: string;
  columns: number;
  measureRef: (element: HTMLTableSectionElement | null) => void;
}) {
  const t = useT();
  const { row, index, locale } = props;
  const rowProps = {
    "data-row-index": index,
    "aria-rowindex": index + 2,
    "aria-selected": props.selected,
    tabIndex: props.selected ? 0 : -1,
  };
  if (!row) {
    return (
      <tbody ref={props.measureRef} data-index={index}>
        <tr className="register-row" aria-busy="true" {...rowProps}>
          <td colSpan={props.columns} className="muted">
            {t("register.loadingRow")}
          </td>
        </tr>
      </tbody>
    );
  }
  const moved = !/^-?0*\.?0*$/.test(row.amount);
  return (
    <tbody ref={props.measureRef} data-index={index}>
      <tr className="register-row" {...rowProps}>
        <td data-field="date">{formatDate(row.date, locale)}</td>
        <td className="register-text">
          <div className={row.trade ? "row-words" : "row-words muted"}>
            {row.trade ? tradeWord(t, row.trade) : t("register.trade.typed")}
          </div>
        </td>
        <td data-field="description" className="register-text">
          <Description row={row} />
        </td>
        <td className="register-state">
          <StateCell state={row.state} />
        </td>
        <td className="num">
          {moved && <Figure amount={row.amount} commodity={props.commodity} />}
        </td>
        <td className="num">
          {moved && row.price !== null && formatDecimal(row.price, locale).text}
        </td>
        <td className="num">
          {row.value !== null && row.valueCurrency !== null && (
            <Figure amount={row.value} commodity={row.valueCurrency} showCode />
          )}
        </td>
        {props.shownIn && (
          <td className="num">
            <Converted row={row} currency={props.shownIn} />
          </td>
        )}
        <td className="num">
          <Figure amount={row.balance} commodity={props.commodity} />
        </td>
      </tr>
    </tbody>
  );
});

/** What a transaction says, its memo, and a clip where documents are linked to it. */
function Description({ row }: { row: RegisterRow }) {
  const t = useT();
  return (
    <div className="row-words">
      {row.description}
      {/* The dot keeps to the words before it, should the memo start a line of its own. */}
      {row.memo && (
        <span className="muted">
          {"\u00a0·"} {row.memo}
        </span>
      )}
      {row.documents > 0 && (
        <span className="register-clip">
          <Icon name="paperclip" size={16} />
          <span className="sr-only">, {t("register.documents", { count: row.documents })}</span>
        </span>
      )}
    </div>
  );
}

/** A row's amount in the currency it is shown in too, or a word where it had no rate. */
function Converted({ row, currency }: { row: RegisterRow; currency: CommodityView }) {
  const t = useT();
  if (row.converted === null) {
    return <span className="muted">{t("register.noRateShort")}</span>;
  }
  return <Figure amount={row.converted} commodity={currency} />;
}

/** An account's path below the account the register is of: Fresh for Expenses:Food:Fresh. */
function ownName(path: string, root: string): string {
  return path.startsWith(`${root}:`) ? path.slice(root.length + 1) : path;
}

function OtherSide({ row, t }: { row: RegisterRow; t: Translate }) {
  switch (row.other.type) {
    case "account":
      return <WithPath text={row.other.path} />;
    case "split":
      return <span className="muted">{t("register.other.split", { count: row.other.count })}</span>;
    case "none":
      return <span className="muted">{t("register.other.none")}</span>;
  }
}

/**
 * Whether a split is cleared, as a switch: the word and a tick when it is, and the same
 * word for a screen reader either way, with the switch's state saying which. A
 * reconciled split is settled against a statement, so it is shown but not switched here.
 */
function StateCell({ state }: { state: ReconcileState }) {
  const t = useT();
  if (state === "reconciled") {
    return <StateMark state="reconciled" />;
  }
  const cleared = state === "cleared";
  return (
    <button
      type="button"
      className="state-toggle"
      data-action="toggle"
      aria-pressed={cleared}
      // The row has the keyboard's attention; Space on it does the same.
      tabIndex={-1}
    >
      <Icon name="check" size={18} />
      <span className={cleared ? undefined : "sr-only"}>{t("register.state.cleared")}</span>
    </button>
  );
}
