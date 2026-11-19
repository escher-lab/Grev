// The transactions not yet reconciled, to tick off against the statement: those dated up
// to the statement's date, then, apart, those after it, which a bank sometimes books
// late. Only the rows on screen are drawn, so an account never reconciled before, with
// years of transactions, ticks as easily as a month's.
//
// Up and down move between transactions, Space ticks or unticks one, and a click does too.

import { defaultRangeExtractor, type Range, useVirtualizer } from "@tanstack/react-virtual";
import {
  type KeyboardEvent,
  type MouseEvent,
  memo,
  useCallback,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { AccountKind, CommodityView, ReconcileEntry } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { useT } from "../../i18n";
import { COLUMN_NAMES, holdsMoney } from "../register/kinds";

const COLUMNS = 6;

type Item = { type: "entry"; entry: ReconcileEntry } | { type: "heading"; count: number };

export function ReconcileTable(props: {
  upTo: readonly ReconcileEntry[];
  after: readonly ReconcileEntry[];
  ticked: ReadonlySet<string>;
  kind: AccountKind;
  commodity: CommodityView;
  onToggle: (entry: ReconcileEntry) => void;
}) {
  const t = useT();
  const locale = readerLocale();
  const keysId = useId();
  const names = COLUMN_NAMES[props.kind];
  const money = holdsMoney(props.kind);

  const items = useMemo<Item[]>(() => {
    const list: Item[] = props.upTo.map((entry) => ({ type: "entry", entry }));
    if (props.after.length > 0) {
      list.push({ type: "heading", count: props.after.length });
      for (const entry of props.after) {
        list.push({ type: "entry", entry });
      }
    }
    return list;
  }, [props.upTo, props.after]);
  const count = items.length;
  const isEntry = (index: number) => items[index]?.type === "entry";

  const firstEntry = items.findIndex((item) => item.type === "entry");
  const [active, setActive] = useState<number | null>(null);
  const activeIndex =
    active !== null && active < count && isEntry(active)
      ? active
      : firstEntry >= 0
        ? firstEntry
        : null;

  const scrollRef = useRef<HTMLDivElement>(null);
  const headRef = useRef<HTMLTableSectionElement>(null);
  const [headHeight, setHeadHeight] = useState(0);
  const [rowHeight] = useState(rowHeightInPixels);
  useLayoutEffect(() => {
    setHeadHeight(headRef.current?.offsetHeight ?? 0);
  }, []);

  // The row with the cursor stays drawn, so focus never falls out of the list.
  const pinnedKey = activeIndex ?? -1;
  const rangeExtractor = useCallback(
    (range: Range) => {
      const indexes = new Set(defaultRangeExtractor(range));
      if (pinnedKey >= 0 && pinnedKey < range.count) {
        indexes.add(pinnedKey);
      }
      return [...indexes].sort((a, b) => a - b);
    },
    [pinnedKey],
  );
  const virtualizer = useVirtualizer<HTMLDivElement, HTMLTableSectionElement>({
    count,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 8,
    scrollMargin: headHeight,
    scrollPaddingStart: headHeight,
    rangeExtractor,
  });

  const focusRequest = useRef<number | null>(null);
  useLayoutEffect(() => {
    const wanted = focusRequest.current;
    if (wanted === null) {
      return;
    }
    const row = scrollRef.current?.querySelector<HTMLElement>(`tr[data-row-index="${wanted}"]`);
    if (row) {
      focusRequest.current = null;
      row.focus({ preventScroll: true });
    }
  });

  /** Moves the cursor to the nearest transaction from `index` in direction `step`. */
  function focusNear(index: number, step: 1 | -1) {
    let next = Math.min(Math.max(index, 0), count - 1);
    while (next >= 0 && next < count && !isEntry(next)) {
      next += step;
    }
    if (next < 0 || next >= count) {
      return;
    }
    setActive(next);
    focusRequest.current = next;
    virtualizer.scrollToIndex(next, { align: "auto" });
  }

  function rowsPerScreen(): number {
    const height = (scrollRef.current?.clientHeight ?? 0) - headHeight;
    return Math.max(1, Math.floor(height / rowHeight) - 1);
  }

  function indexOf(target: EventTarget): number | null {
    if (!(target instanceof Element)) {
      return null;
    }
    const row = target.closest<HTMLElement>("tr[data-row-index]");
    return row ? Number(row.dataset.rowIndex) : null;
  }

  function onKeyDown(event: KeyboardEvent<HTMLTableElement>) {
    if (!(event.target instanceof HTMLTableRowElement) || event.altKey || event.ctrlKey) {
      return;
    }
    const index = indexOf(event.target);
    if (index === null) {
      return;
    }
    switch (event.key) {
      case "ArrowDown":
        focusNear(index + 1, 1);
        break;
      case "ArrowUp":
        focusNear(index - 1, -1);
        break;
      case "PageDown":
        focusNear(index + rowsPerScreen(), 1);
        break;
      case "PageUp":
        focusNear(index - rowsPerScreen(), -1);
        break;
      case "Home":
        focusNear(0, 1);
        break;
      case "End":
        focusNear(count - 1, -1);
        break;
      case " ": {
        const item = items[index];
        if (item?.type === "entry") {
          props.onToggle(item.entry);
        }
        break;
      }
      default:
        return;
    }
    event.preventDefault();
  }

  function onClick(event: MouseEvent<HTMLTableElement>) {
    const index = indexOf(event.target);
    const item = index === null ? undefined : items[index];
    if (index === null || item?.type !== "entry") {
      return;
    }
    setActive(index);
    props.onToggle(item.entry);
  }

  const bodies = [];
  let reached = headHeight;
  for (const virtual of virtualizer.getVirtualItems()) {
    if (virtual.start > reached) {
      bodies.push(<Spacer key={`gap-${virtual.index}`} height={virtual.start - reached} />);
    }
    const item = items[virtual.index];
    if (item?.type === "heading") {
      bodies.push(
        <tbody key={virtual.key} ref={virtualizer.measureElement} data-index={virtual.index}>
          <tr className="register-row reconcile-heading" data-row-index={virtual.index}>
            <th colSpan={COLUMNS} scope="rowgroup">
              {t("reconcile.after")}
            </th>
          </tr>
        </tbody>,
      );
    } else if (item) {
      bodies.push(
        <EntryRow
          key={virtual.key}
          index={virtual.index}
          entry={item.entry}
          ticked={props.ticked.has(item.entry.splitId)}
          active={virtual.index === activeIndex}
          commodity={props.commodity}
          money={money}
          locale={locale}
          measureRef={virtualizer.measureElement}
        />,
      );
    }
    reached = virtual.end;
  }
  const rest = virtualizer.getTotalSize() + headHeight - reached;
  if (rest > 0) {
    bodies.push(<Spacer key="rest" height={rest} />);
  }

  return (
    <div className="register-scroll reconcile-scroll" ref={scrollRef} data-scroll-root="">
      <table
        className="table register-table reconcile-table"
        // A real table keeps its rows and headings for assistive technology; the grid role
        // adds that its rows are moved between and ticked with the keyboard.
        // biome-ignore lint/a11y/noNoninteractiveElementToInteractiveRole: an ARIA data grid.
        role="grid"
        aria-label={t("reconcile.caption")}
        aria-describedby={keysId}
        aria-rowcount={count + 1}
        onKeyDown={onKeyDown}
        onClick={onClick}
      >
        <colgroup>
          <col className="col-tick" />
          <col className="col-date" />
          <col className="col-number" />
          <col className="col-description" />
          <col className="col-figure" />
          <col className="col-figure" />
        </colgroup>
        <thead ref={headRef}>
          <tr aria-rowindex={1}>
            <th scope="col">
              <span className="sr-only">{t("reconcile.column.tick")}</span>
            </th>
            <th scope="col">{t("register.column.date")}</th>
            <th scope="col">{t("register.column.number")}</th>
            <th scope="col">{t("register.column.description")}</th>
            <th scope="col" className="num">
              {t(names.debit)}
            </th>
            <th scope="col" className="num">
              {t(names.credit)}
            </th>
          </tr>
        </thead>
        {bodies}
      </table>
      <p id={keysId} className="sr-only">
        {t("reconcile.keys")}
      </p>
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

const EntryRow = memo(function EntryRow(props: {
  index: number;
  entry: ReconcileEntry;
  ticked: boolean;
  active: boolean;
  commodity: CommodityView;
  money: boolean;
  locale: string;
  measureRef: (element: HTMLTableSectionElement | null) => void;
}) {
  const t = useT();
  const { entry, locale } = props;
  const shown = formatAmount(entry.amount, props.commodity, { locale });
  const date = formatDate(entry.date, locale);
  return (
    <tbody ref={props.measureRef} data-index={props.index}>
      <tr
        className="register-row reconcile-row"
        data-row-index={props.index}
        aria-rowindex={props.index + 2}
        aria-selected={props.ticked}
        tabIndex={props.active ? 0 : -1}
      >
        <td className="reconcile-tick">
          <input
            type="checkbox"
            tabIndex={-1}
            checked={props.ticked}
            // The row takes the click and ticks it; the box only shows it.
            readOnly
            aria-label={t("reconcile.tick", { description: entry.description, date })}
          />
        </td>
        <td>{date}</td>
        <td>{entry.number ?? ""}</td>
        <td className="register-text">
          {entry.description}
          {entry.memo && <span className="muted"> · {entry.memo}</span>}
        </td>
        <td className="num">{!shown.negative && shown.magnitude}</td>
        <td className={props.money ? "num neg" : "num"}>{shown.negative && shown.magnitude}</td>
      </tr>
    </tbody>
  );
});

/** The height of a row in pixels: 2.75rem, at whatever size the reader has set. */
function rowHeightInPixels(): number {
  const root = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  return Math.round((Number.isFinite(root) && root > 0 ? root : 16) * 2.75);
}
