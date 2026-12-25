// The lines in the inbox, one row each: when, what the bank says, where the money would
// go, and how sure the inbox is. Only the rows on screen are drawn, so ten thousand lines
// from a year of statements scroll as easily as ten. What the bank says, where the money
// would go and why are shown in full, so a row takes as many lines as they need.
//
// The keyboard does everything. Up and down move between lines, Enter enters one as
// proposed, A chooses its account, D puts it aside, Space selects it, R makes a rule from
// it and I shows it in full.

import {
  type KeyboardEvent,
  type MouseEvent,
  memo,
  type ReactNode,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Icon } from "../../components/Icon";
import { useGrowingRows } from "../../components/useGrowingRows";
import { useNewListFromTop } from "../../components/useNewListFromTop";
import type { AccountKind, AccountView, InboxRow, InboxShow } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { type Translate, useT } from "../../i18n";
import { AccountDrawer } from "../accounts/AccountDrawer";
import { likelyKind, nameIn } from "../accounts/account";
import { offeredAccounts } from "../accounts/offered";
import { Combobox, PathChoice } from "../register/Combobox";
import { matchAccounts } from "../register/draft";
import { useInboxRows } from "./data";
import { Destination, LevelStatus, reasonFor } from "./proposal";

const COLUMNS = 8;

export interface InboxActions {
  onEnter(lines: string[]): void;
  onDismiss(lines: string[]): void;
  onRestore(lines: string[]): void;
  onChoose(row: InboxRow, account: AccountView): void;
  onMakeRule(row: InboxRow): void;
  onShow(row: InboxRow): void;
  onToggleSelect(row: InboxRow): void;
}

export function InboxTable(
  props: InboxActions & {
    /** The account the inbox is narrowed to, or empty for all. */
    account: string;
    show: InboxShow;
    filter: string;
    count: number;
    accounts: readonly AccountView[];
    selected: ReadonlySet<string>;
  },
) {
  const t = useT();
  const locale = readerLocale();
  const keysId = useId();
  const { count } = props;
  const dismissedView = props.show === "dismissed";

  const [active, setActive] = useState<number | null>(null);
  const activeIndex = count === 0 ? null : Math.min(Math.max(active ?? 0, 0), count - 1);
  const [choosing, setChoosing] = useState<{ index: number; id: string; text: string } | null>(
    null,
  );
  // An account the book has not got, wanted for a line, while its drawer is open, and then the
  // one made there.
  const [adding, setAdding] = useState<{
    row: InboxRow;
    typed: string;
    likely: AccountKind;
  } | null>(null);
  const [made, setMade] = useState<{ row: InboxRow; account: AccountView } | null>(null);

  const scrollRef = useRef<HTMLDivElement>(null);
  const headRef = useRef<HTMLTableSectionElement>(null);
  const rows = useGrowingRows<HTMLTableSectionElement>({
    count,
    scrollRef,
    headRef,
    kept: [activeIndex, choosing?.index ?? null],
  });
  const { virtualizer, headHeight } = rows;
  const items = virtualizer.getVirtualItems();
  const rowAt = useInboxRows(
    props.account,
    props.show,
    props.filter,
    items.map((item) => item.index),
    count,
  );

  const offered = useMemo(() => offeredAccounts(props.accounts), [props.accounts]);

  // --- moving the cursor --------------------------------------------------------------

  function focusRow(index: number) {
    if (count === 0) {
      return;
    }
    const next = Math.min(Math.max(index, 0), count - 1);
    setActive(next);
    rows.goTo(next);
  }

  // When the row with the cursor is taken away (the last line, entered or put aside), focus
  // goes to the row that takes its place rather than leaving the list.
  const rowHadFocus = useRef(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the count changes.
  useLayoutEffect(() => {
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (rowHadFocus.current && lost && activeIndex !== null) {
      focusRow(activeIndex);
    }
  }, [count]);

  // Another search, account or view is another list: the cursor starts again on its first row,
  // and the focus follows it if it was in the list.
  useNewListFromTop([props.account, props.show, props.filter], () => {
    if (rows.isGoing() || scrollRef.current?.contains(document.activeElement)) {
      focusRow(0);
    } else {
      setActive(null);
      rows.hold(null);
      virtualizer.scrollToOffset(0);
    }
  });

  function startChoosing(index: number, row: InboxRow) {
    if (dismissedView) {
      return;
    }
    setActive(index);
    setChoosing({
      index,
      id: row.lineId,
      text: row.proposal.type === "account" ? row.proposal.account.path : "",
    });
  }

  function stopChoosing(returnFocus: boolean) {
    const index = choosing?.index ?? null;
    setChoosing(null);
    if (returnFocus && index !== null) {
      focusRow(index);
    }
  }

  // An account made for a line is chosen for it once its drawer has gone. Until then the drawer
  // keeps the focus to itself, and the line could not have it back.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only as the drawer goes.
  useEffect(() => {
    if (adding === null && made !== null) {
      setMade(null);
      stopChoosing(true);
      props.onChoose(made.row, made.account);
    }
  }, [adding, made]);

  // --- the keyboard and the mouse -----------------------------------------------------

  function rowFromEvent(target: EventTarget): { index: number; row?: InboxRow } | null {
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
        focusRow(index + 1);
        break;
      case "ArrowUp":
        focusRow(index - 1);
        break;
      case "PageDown":
        focusRow(rows.screenfulFrom(index, 1));
        break;
      case "PageUp":
        focusRow(rows.screenfulFrom(index, -1));
        break;
      case "Home":
        focusRow(0);
        break;
      case "End":
        focusRow(count - 1);
        break;
      case "Enter":
        if (row) {
          (dismissedView ? props.onRestore : props.onEnter)([row.lineId]);
        }
        break;
      case " ":
        if (row) {
          props.onToggleSelect(row);
        }
        break;
      case "a":
      case "A":
        if (row) {
          startChoosing(index, row);
        }
        break;
      case "d":
      case "D":
      case "Delete":
        if (row && !dismissedView) {
          props.onDismiss([row.lineId]);
        }
        break;
      case "r":
      case "R":
        if (row) {
          props.onMakeRule(row);
        }
        break;
      case "i":
      case "I":
        if (row) {
          props.onShow(row);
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
    const action =
      event.target instanceof Element
        ? event.target.closest<HTMLElement>("[data-action]")?.dataset.action
        : undefined;
    const row = found.row;
    setActive(found.index);
    rows.hold(found.index);
    if (!row) {
      return;
    }
    switch (action) {
      case "enter":
        props.onEnter([row.lineId]);
        break;
      case "restore":
        props.onRestore([row.lineId]);
        break;
      case "choose":
        startChoosing(found.index, row);
        break;
    }
  }

  function onDoubleClick(event: MouseEvent<HTMLTableElement>) {
    if (!(event.target instanceof Element) || event.target.closest("[data-action]")) {
      return;
    }
    const found = rowFromEvent(event.target);
    if (found?.row) {
      props.onShow(found.row);
    }
  }

  // --- drawing ---------------------------------------------------------------------------

  function renderItem(index: number, key: string | number | bigint): ReactNode {
    const row = rowAt(index);
    const choosingHere = choosing !== null && choosing.index === index && row !== undefined;
    return (
      <LineRow
        key={String(key)}
        index={index}
        row={row}
        selected={index === activeIndex}
        checked={row !== undefined && props.selected.has(row.lineId)}
        dismissedView={dismissedView}
        locale={locale}
        measureRef={virtualizer.measureElement}
        onToggleSelect={props.onToggleSelect}
        chooser={
          choosingHere && row && choosing ? (
            <AccountChooser
              row={row}
              text={choosing.text}
              accounts={offered.filter((account) => account.id !== row.account.id)}
              onType={(text) => setChoosing((current) => current && { ...current, text })}
              onChoose={(account) => {
                stopChoosing(true);
                props.onChoose(row, account);
              }}
              adding={adding !== null}
              onAdd={(typed) =>
                setAdding({
                  row,
                  typed,
                  likely: likelyKind(row.account.kind, !row.amount.startsWith("-")),
                })
              }
              onCancel={stopChoosing}
            />
          ) : null
        }
      />
    );
  }

  const bodies: ReactNode[] = [];
  let reached = headHeight;
  for (const item of items) {
    if (item.start > reached) {
      bodies.push(<Spacer key={`gap-${item.index}`} height={item.start - reached} />);
    }
    bodies.push(renderItem(item.index, item.key));
    reached = item.end;
  }
  const rest = virtualizer.getTotalSize() + headHeight - reached;
  if (rest > 0) {
    bodies.push(<Spacer key="rest" height={rest} />);
  }

  return (
    <div className="register-scroll inbox-scroll" ref={scrollRef} data-scroll-root="">
      <table
        className={`table register-table inbox-table${dismissedView ? " inbox-aside" : ""}`}
        // A real table keeps its rows and column headings for assistive technology; the
        // grid role adds that its rows are moved between and acted on with the keyboard.
        // biome-ignore lint/a11y/noNoninteractiveElementToInteractiveRole: an ARIA data grid.
        role="grid"
        aria-label={t("inbox.table.caption")}
        aria-describedby={keysId}
        aria-rowcount={count + 1}
        onKeyDown={onKeyDown}
        onFocus={(event) => {
          if (event.target instanceof HTMLTableRowElement) {
            rowHadFocus.current = true;
          }
        }}
        onBlur={(event) => {
          const next = event.relatedTarget;
          if (next instanceof Node && !event.currentTarget.contains(next)) {
            rowHadFocus.current = false;
          }
        }}
        onClick={onClick}
        onDoubleClick={onDoubleClick}
      >
        <colgroup>
          <col className="col-select" />
          <col className="col-date" />
          <col className="col-description" />
          <col className="col-account" />
          <col className="col-proposal" />
          <col className="col-figure" />
          <col className="col-figure" />
          <col className="col-action" />
        </colgroup>
        <thead ref={headRef}>
          <tr aria-rowindex={1}>
            <th scope="col">
              <span className="sr-only">{t("inbox.column.select")}</span>
            </th>
            <th scope="col">{t("inbox.column.date")}</th>
            <th scope="col">{t("inbox.column.description")}</th>
            <th scope="col">{t("inbox.column.account")}</th>
            <th scope="col">{t("inbox.column.proposal")}</th>
            <th scope="col" className="num">
              {t("inbox.column.in")}
            </th>
            <th scope="col" className="num">
              {t("inbox.column.out")}
            </th>
            <th scope="col">
              <span className="sr-only">{t("inbox.column.action")}</span>
            </th>
          </tr>
        </thead>
        {bodies}
      </table>
      <p id={keysId} className="sr-only">
        {t("inbox.keys")}
      </p>
      <AccountDrawer
        target={adding}
        onClose={() => setAdding(null)}
        onDone={(_said, outcome) => {
          if (adding && outcome.made) {
            setMade({ row: adding.row, account: outcome.made });
          }
        }}
      />
    </div>
  );
}

/** Choosing the account for one line, in place of its account cell. */
function AccountChooser(props: {
  row: InboxRow;
  text: string;
  accounts: readonly AccountView[];
  onType(text: string): void;
  onChoose(account: AccountView): void;
  /** Whether the drawer for a new account is open. The field keeps what was typed until then. */
  adding: boolean;
  onAdd(typed: string): void;
  onCancel(returnFocus: boolean): void;
}) {
  const t = useT();
  const input = useRef<HTMLInputElement | null>(null);
  const chose = useRef(false);
  const name = nameIn(props.text);
  useLayoutEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: Escape leaves the field.
    <div
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          props.onCancel(true);
        }
      }}
    >
      <Combobox<AccountView>
        label={t("inbox.account.label", { payee: props.row.payee || props.row.memo })}
        listLabel={t("inbox.account.list")}
        value={props.text}
        onType={props.onType}
        options={matchAccounts(props.accounts, props.text)}
        optionKey={(account) => account.id}
        renderOption={(account) => <PathChoice path={account.path} />}
        onChoose={(account) => {
          chose.current = true;
          props.onChoose(account);
        }}
        adding={
          name === ""
            ? undefined
            : {
                label: t("accounts.addNamed", { name }),
                onAdd: () => props.onAdd(props.text),
              }
        }
        onSettle={() => {
          if (!chose.current && !props.adding) {
            props.onCancel(false);
          }
        }}
        inputRef={input}
      />
    </div>
  );
}

function Spacer({ height }: { height: number }) {
  return (
    <tbody className="register-spacer" aria-hidden="true">
      <tr style={{ height }}>
        <td colSpan={COLUMNS} />
      </tr>
    </tbody>
  );
}

const LineRow = memo(function LineRow(props: {
  index: number;
  row: InboxRow | undefined;
  selected: boolean;
  checked: boolean;
  dismissedView: boolean;
  locale: string;
  measureRef: (element: HTMLTableSectionElement | null) => void;
  onToggleSelect(row: InboxRow): void;
  chooser: ReactNode;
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
          <td colSpan={COLUMNS} className="muted">
            {t("inbox.loadingRow")}
          </td>
        </tr>
      </tbody>
    );
  }
  const shown = formatAmount(row.amount, row.account.commodity, { locale });
  const nothing = row.proposal.type === "nothing";
  const payee = row.payee || row.memo;
  return (
    <tbody ref={props.measureRef} data-index={index}>
      <tr className="register-row inbox-row" {...rowProps}>
        <td className="inbox-select">
          <label className="inbox-check">
            <input
              type="checkbox"
              tabIndex={-1}
              checked={props.checked}
              aria-label={t("inbox.select", { payee })}
              onChange={() => props.onToggleSelect(row)}
            />
          </label>
        </td>
        <td>{formatDate(row.date, locale)}</td>
        <td className="register-text">
          <div className="row-words">
            {row.description}
            {/* The dot keeps to the words before it, should the memo start a line of its own. */}
            {row.memo && row.memo !== row.description && (
              <span className="muted">
                {"\u00a0·"} {row.memo}
              </span>
            )}
          </div>
        </td>
        <td
          className="register-text inbox-account"
          data-action={props.dismissedView ? undefined : "choose"}
        >
          {props.chooser ?? (
            <div className={nothing ? "row-words muted" : "row-words"}>
              {nothing && props.dismissedView ? (
                t("inbox.aside.nothing")
              ) : (
                <Destination proposal={row.proposal} t={t} locale={locale} />
              )}
            </div>
          )}
        </td>
        <td className="register-text">
          <div className="row-words">
            <ProposalCell row={row} t={t} />
          </div>
        </td>
        <td className="num">{!shown.negative && shown.magnitude}</td>
        <td className="num neg">{shown.negative && shown.magnitude}</td>
        <td className="inbox-action">
          {props.dismissedView ? (
            <button type="button" className="btn btn-ghost" data-action="restore" tabIndex={-1}>
              <Icon name="restore" size={18} />
              {t("inbox.restore")}
            </button>
          ) : (
            <button type="button" className="btn btn-ghost" data-action="enter" tabIndex={-1}>
              {t("inbox.enter")}
            </button>
          )}
        </td>
      </tr>
    </tbody>
  );
});

function ProposalCell({ row, t }: { row: InboxRow; t: Translate }) {
  if (row.state !== "waiting") {
    return <span className="muted">{t(`line.state.${row.state}` as const)}</span>;
  }
  return (
    <>
      <LevelStatus level={row.level} t={t} />{" "}
      <span className="muted inbox-reason">{reasonFor(t, row.proposal)}</span>
    </>
  );
}
