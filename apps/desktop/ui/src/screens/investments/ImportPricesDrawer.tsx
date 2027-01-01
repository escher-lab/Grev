// Bringing prices in from a file. The person drops a CSV file or chooses one; the drawer shows
// which column holds what, what each line prices, and which lines would be left out and why.
// A file of one security's prices, as a quote site exports it, needs the security chosen.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type DragEvent, useId, useRef, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { DateOrder, DecimalMark, PriceFileInput, PriceLayoutView } from "../../engine";
import { readerLocale, withUnit } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, type MessageId, translateOr, useT } from "../../i18n";
import { toBase64 } from "../inbox/layout";
import { priceText } from "./InvestmentsHead";

const DATE_ORDERS: readonly DateOrder[] = ["ymd", "dmy", "mdy"];
const DECIMALS: readonly DecimalMark[] = ["point", "comma"];
const DECIMAL_WORDS: Record<DecimalMark, MessageId> = {
  point: "layout.decimal.point",
  comma: "layout.decimal.comma",
};

/** Which column of the layout a choice sets. */
type Column = "date" | "price" | "symbol" | "currency";

let chosenSoFar = 0;

export function ImportPricesDrawer(props: {
  open: boolean;
  onClose: () => void;
  onImported: (text: string) => void;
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
        <Dialog className="drawer drawer-wide">{props.open && <ImportPrices {...props} />}</Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function ImportPrices(props: { onClose: () => void; onImported: (text: string) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const ids = {
    date: useId(),
    price: useId(),
    symbol: useId(),
    currency: useId(),
    order: useId(),
    decimal: useId(),
    security: useId(),
    inCurrency: useId(),
  };
  const inputRef = useRef<HTMLInputElement>(null);
  const [file, setFile] = useState<{ fileName: string; content: string; token: number } | null>(
    null,
  );
  const [layout, setLayout] = useState<PriceLayoutView | null>(null);
  const [security, setSecurity] = useState("");
  const [currency, setCurrency] = useState("");
  const [dragging, setDragging] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<unknown>(null);
  const list = useQuery({ queryKey: keys.priceList, queryFn: () => engine.priceList() });

  const input: PriceFileInput = {
    fileName: file?.fileName ?? "",
    content: file?.content ?? "",
    ...(layout ? { layout } : {}),
    ...(security ? { commodity: security } : {}),
    ...(currency ? { currency } : {}),
  };
  const preview = useQuery({
    // Not one of the book's queries: nothing is kept once the drawer closes.
    queryKey: ["pricePreview", file?.token ?? 0, JSON.stringify(input)],
    queryFn: () => engine.previewPrices(input),
    enabled: file !== null,
    placeholderData: (previous) => previous,
    gcTime: 0,
  });

  async function take(chosen: File | undefined) {
    if (!chosen) {
      return;
    }
    setProblem(null);
    const bytes = new Uint8Array(await chosen.arrayBuffer());
    setLayout(null);
    chosenSoFar += 1;
    setFile({ fileName: chosen.name, content: toBase64(bytes), token: chosenSoFar });
  }

  function onDrop(event: DragEvent<HTMLDivElement>) {
    event.preventDefault();
    setDragging(false);
    void take(event.dataTransfer.files[0]);
  }

  const view = preview.data;
  const shown = layout ?? view?.layout ?? null;
  const columnNames = Array.from({ length: view?.columns ?? 0 }, (_, index) => {
    const name = view?.header[index]?.trim();
    return t("importPrices.column.option", { number: index + 1, name: name || "" }).replace(
      /:\s*$/,
      "",
    );
  });
  const setColumn = (column: Column, value: string) => {
    if (!shown) {
      return;
    }
    const chosen = value === "" ? null : Number(value);
    setLayout({ ...shown, [column]: chosen });
  };
  const securities = (list.data?.entries ?? []).filter(
    (entry) => entry.commodity.kind !== "currency",
  );
  const currencies = list.data
    ? [
        list.data.baseCurrency,
        ...list.data.entries
          .filter((entry) => entry.commodity.kind === "currency")
          .map((entry) => entry.commodity),
      ]
    : [];

  async function bringIn() {
    if (!file || !view) {
      return;
    }
    setBusy(true);
    setProblem(null);
    try {
      const outcome = await engine.dispatch({ type: "importPrices", ...input });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const count = outcome.result.type === "pricesImported" ? outcome.result.count : 0;
      props.onImported(t("importPrices.done", { count, file: file.fileName }));
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const columnSelect = (column: Column, id: string, label: MessageId, optional: boolean) => (
    <div className="field">
      <label htmlFor={id}>{t(label)}</label>
      <select
        id={id}
        value={shown?.[column] ?? ""}
        onChange={(event) => setColumn(column, event.target.value)}
      >
        <option value="" disabled={!optional}>
          {t(optional ? "importPrices.column.none" : "importPrices.column.choose")}
        </option>
        {columnNames.map((name, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: columns are known by their position.
          <option key={index} value={index}>
            {name}
          </option>
        ))}
      </select>
    </div>
  );

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("importPrices.title")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("importPrices.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <div className="body">
        <input
          ref={inputRef}
          type="file"
          className="sr-only"
          tabIndex={-1}
          aria-hidden="true"
          accept=".csv,.txt"
          onChange={(event) => void take(event.target.files?.[0])}
        />
        {/* biome-ignore lint/a11y/noStaticElementInteractions: a drop target; the button inside it is the way in by keyboard. */}
        <div
          className={dragging ? "dropzone dropzone-over" : "dropzone"}
          onDragOver={(event) => {
            event.preventDefault();
            setDragging(true);
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={onDrop}
        >
          <Icon name="upload" size={28} />
          <p>{file ? file.fileName : t("importPrices.drop")}</p>
          <p className="muted">{t("importPrices.forms")}</p>
          <button type="button" className="btn" onClick={() => inputRef.current?.click()}>
            {t(file ? "importPrices.another" : "importPrices.choose")}
          </button>
        </div>

        {file && preview.isPending && (
          <p role="status">{t("importPrices.reading", { file: file.fileName })}</p>
        )}
        {preview.isError && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, preview.error)}</span>
          </div>
        )}

        {view && shown && (
          <>
            <p role="status">
              <strong>{t("importPrices.summary", { count: view.count })}</strong>
            </p>

            <fieldset className="import-prices-columns">
              <legend>{t("importPrices.columns")}</legend>
              {columnSelect("date", ids.date, "importPrices.column.date", false)}
              {columnSelect("price", ids.price, "importPrices.column.price", false)}
              {columnSelect("symbol", ids.symbol, "importPrices.column.symbol", true)}
              {columnSelect("currency", ids.currency, "importPrices.column.currency", true)}
              <div className="field">
                <label htmlFor={ids.order}>{t("importStatement.dateOrder")}</label>
                <select
                  id={ids.order}
                  value={shown.dateOrder}
                  onChange={(event) =>
                    setLayout({ ...shown, dateOrder: event.target.value as DateOrder })
                  }
                >
                  {DATE_ORDERS.map((order) => (
                    <option key={order} value={order}>
                      {t(`importStatement.dateOrder.${order}` as MessageId)}
                    </option>
                  ))}
                </select>
                {!view.dateOrderCertain && (
                  <span className="field-hint">{t("importStatement.dateOrder.guess")}</span>
                )}
              </div>
              <div className="field">
                <label htmlFor={ids.decimal}>{t("layout.decimal")}</label>
                <select
                  id={ids.decimal}
                  value={shown.decimal}
                  onChange={(event) =>
                    setLayout({ ...shown, decimal: event.target.value as DecimalMark })
                  }
                >
                  {DECIMALS.map((mark) => (
                    <option key={mark} value={mark}>
                      {t(DECIMAL_WORDS[mark])}
                    </option>
                  ))}
                </select>
              </div>
            </fieldset>

            {shown.symbol === null && (
              <div className="field">
                <label htmlFor={ids.security}>{t("importPrices.security")}</label>
                <select
                  id={ids.security}
                  value={security}
                  aria-describedby={`${ids.security}-hint`}
                  onChange={(event) => setSecurity(event.target.value)}
                >
                  <option value="" disabled>
                    {t("importPrices.security.none")}
                  </option>
                  {securities.map((entry) => (
                    <option key={entry.commodity.id} value={entry.commodity.id}>
                      {entry.exchange
                        ? `${entry.exchange}:${entry.commodity.code}`
                        : entry.commodity.code}{" "}
                      {entry.commodity.name}
                    </option>
                  ))}
                </select>
                <span id={`${ids.security}-hint`} className="field-hint">
                  {t("importPrices.security.hint")}
                </span>
              </div>
            )}
            <div className="field">
              <label htmlFor={ids.inCurrency}>{t("importPrices.currency")}</label>
              <select
                id={ids.inCurrency}
                value={currency || list.data?.baseCurrency.id || ""}
                aria-describedby={`${ids.inCurrency}-hint`}
                onChange={(event) => setCurrency(event.target.value)}
              >
                {currencies.map((option) => (
                  <option key={option.id} value={option.id}>
                    {option.code}
                  </option>
                ))}
              </select>
              <span id={`${ids.inCurrency}-hint`} className="field-hint">
                {t("importPrices.currency.hint")}
              </span>
            </div>

            {!view.complete && (
              <div className="banner banner-warning" role="status">
                <Icon name="warning" />
                <span>{t("importPrices.incomplete")}</span>
              </div>
            )}

            {view.problems.length > 0 && (
              <section aria-labelledby="import-prices-problems">
                <h3 id="import-prices-problems" className="status status-warning">
                  <Icon name="warning" size={18} />
                  {t("importPrices.problems", { count: view.problems.length })}
                </h3>
                <ul className="import-notes">
                  {view.problems.slice(0, 50).map((found) => {
                    const reason = translateOr(t, `importPrices.problem.${found.code}`, found.code);
                    return (
                      <li key={`${found.line}-${found.code}`}>
                        {found.text
                          ? t("importPrices.problemText", {
                              line: found.line,
                              reason,
                              text: found.text,
                            })
                          : t("importPrices.problemLine", { line: found.line, reason })}
                      </li>
                    );
                  })}
                </ul>
              </section>
            )}

            {view.prices.length > 0 && (
              // Not in a scrolling wrapper: inside the drawer's body, which scrolls already, one
              // would be given no height at all.
              <section>
                <table className="table">
                  <caption className="sr-only">{t("importPrices.caption")}</caption>
                  <thead>
                    <tr>
                      <th scope="col" className="num">
                        {t("importPrices.column.line")}
                      </th>
                      <th scope="col">{t("priceHistory.column.date")}</th>
                      <th scope="col">{t("importPrices.column.security")}</th>
                      <th scope="col" className="num">
                        {t("priceHistory.column.price")}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {view.prices.map((line) => (
                      <tr key={line.line}>
                        <td className="num">{line.line.toLocaleString(locale)}</td>
                        <td>{formatDate(line.date, locale)}</td>
                        <td>{line.commodity.code}</td>
                        <td className="num">
                          {withUnit(priceText(line.price, locale), line.currency.code)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            )}
          </>
        )}

        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </div>

      <footer>
        <button
          type="button"
          className="btn btn-primary"
          disabled={busy || !view || view.count === 0}
          onClick={() => void bringIn()}
        >
          {t("importPrices.bringIn", { count: view?.count ?? 0 })}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("importPrices.close")}
        </button>
      </footer>
    </>
  );
}
