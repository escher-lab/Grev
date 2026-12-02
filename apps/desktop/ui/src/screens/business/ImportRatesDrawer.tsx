// Bringing in tax rates from a file, such as a state's published table of its local rates.
// The file is read as it is chosen, and the columns that hold the codes, names, rates and dates
// are proposed; each can be changed, and the lines it would bring in are shown before anything
// is, each saying whether it is a new rate, a new value, or no change.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type DragEvent, type FormEvent, useId, useRef, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { RateWritten, TaxRateChange, TaxRateFileInput, TaxRateLayoutView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { type MessageId, translateOr, useT } from "../../i18n";
import { toBase64 } from "../inbox/layout";
import { SelectField, TextField } from "./ContactDrawer";
import { AccountField, DrawerHead, ProblemNote, SideDrawer } from "./parts";
import { percentText } from "./TaxScreen";

interface Chosen {
  fileName: string;
  content: string;
}

export function ImportRatesDrawer(props: {
  isOpen: boolean;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.isOpen} onClose={props.onClose} wide>
      <ImportForm {...props} />
    </SideDrawer>
  );
}

const CHANGE_WORDS: Record<TaxRateChange, MessageId> = {
  new: "importRates.change.new",
  value: "importRates.change.value",
  same: "importRates.change.same",
};

function ImportForm(props: { onClose: () => void; onDone: (text: string) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [dragging, setDragging] = useState(false);
  const [file, setFile] = useState<Chosen | null>(null);
  const [layout, setLayout] = useState<TaxRateLayoutView | undefined>(undefined);
  const [from, setFrom] = useState("");
  const [sales, setSales] = useState("Liabilities:Sales tax payable");
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const input = (chosen: Chosen): TaxRateFileInput => ({
    fileName: chosen.fileName,
    content: chosen.content,
    layout,
    from: from === "" ? undefined : from,
    only: [],
    salesAccount: sales,
  });
  const preview = useQuery({
    queryKey: ["taxRatePreview", file?.fileName ?? "", file?.content.length ?? 0, layout, from],
    queryFn: () => (file ? engine.previewTaxRates(input(file)) : Promise.resolve(null)),
    enabled: file !== null,
    // The preview stays while a changed column's answer comes, as the price files' does.
    placeholderData: (previous) => previous,
  });
  const view = preview.data ?? null;
  const shown = view?.layout ?? layout;

  async function choose(chosen: File | undefined) {
    if (!chosen) {
      return;
    }
    setProblem(null);
    setLayout(undefined);
    const bytes = new Uint8Array(await chosen.arrayBuffer());
    setFile({ fileName: chosen.name, content: toBase64(bytes) });
  }

  function onDrop(event: DragEvent<HTMLDivElement>) {
    event.preventDefault();
    setDragging(false);
    void choose(event.dataTransfer.files[0]);
  }

  function changeLayout(patch: Partial<TaxRateLayoutView>) {
    if (shown) {
      setLayout({ ...shown, ...patch });
    }
  }

  async function bringIn(event: FormEvent) {
    event.preventDefault();
    if (!file) {
      return;
    }
    setProblem(null);
    setBusy(true);
    try {
      const outcome = await engine.dispatch({
        type: "importTaxRates",
        ...input(file),
        layout: shown,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const result = outcome.result;
      props.onDone(
        result.type === "taxRatesImported" && result.count > 0
          ? t("tax.imported", { count: result.count })
          : t("tax.importedNothing"),
      );
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const columnName = (index: number) =>
    t("importRates.column.numbered", {
      number: index + 1,
      name: view?.header[index] ?? view?.rows[0]?.[index] ?? "",
    });
  const columnChoice = (
    label: MessageId,
    value: number | null,
    onChange: (column: number | null) => void,
  ) => (
    <SelectField
      label={t(label)}
      value={value === null ? "" : String(value)}
      onChange={(text) => onChange(text === "" ? null : Number(text))}
    >
      <option value="">{t("importRates.column.none")}</option>
      {Array.from({ length: view?.columns ?? 0 }, (_, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: a file's columns are known by their place.
        <option key={index} value={index}>
          {columnName(index)}
        </option>
      ))}
    </SelectField>
  );

  return (
    <>
      <DrawerHead title={t("importRates.title")} onClose={props.onClose} />
      <form id={formId} className="body" onSubmit={bringIn}>
        <input
          ref={inputRef}
          type="file"
          className="sr-only"
          tabIndex={-1}
          aria-hidden="true"
          accept=".csv,.txt,text/csv,text/plain"
          onChange={(event) => void choose(event.target.files?.[0])}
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
          <p>{file ? file.fileName : t("importRates.drop")}</p>
          <p className="muted">{t("importRates.forms")}</p>
          <button type="button" className="btn" onClick={() => inputRef.current?.click()}>
            {t(file ? "importRates.another" : "importRates.choose")}
          </button>
        </div>
        {file && !view && preview.isFetching && (
          <p role="status">{t("importRates.reading", { name: file.fileName })}</p>
        )}
        {view && shown && (
          <>
            <fieldset className="import-prices-columns">
              <legend>{t("importRates.columns")}</legend>
              <div className="trade-row">
                {columnChoice("importRates.column.code", shown.code, (code) =>
                  changeLayout({ code }),
                )}
                {columnChoice("importRates.column.name", shown.name, (name) =>
                  changeLayout({ name }),
                )}
                {columnChoice("importRates.column.rate", shown.rate, (rate) =>
                  changeLayout({ rate }),
                )}
                {columnChoice("importRates.column.from", shown.from, (column) =>
                  changeLayout({ from: column }),
                )}
              </div>
            </fieldset>
            <SelectField
              label={t("importRates.written")}
              value={shown.written}
              onChange={(written) => changeLayout({ written: written as RateWritten })}
            >
              <option value="percent">{t("importRates.written.percent")}</option>
              <option value="fraction">{t("importRates.written.fraction")}</option>
            </SelectField>
            <TextField
              label={t("importRates.from")}
              value={from}
              onChange={setFrom}
              type="date"
              hint={t("importRates.from.hint")}
            />
            <AccountField
              label={t("importRates.salesAccount")}
              value={sales}
              onChange={setSales}
              kinds={["liability"]}
              example="Liabilities:Sales tax payable"
            />
            {!view.complete ? (
              <div className="banner banner-warning" role="status">
                <Icon name="warning" />
                <span>{t("importRates.incomplete")}</span>
              </div>
            ) : (
              <section aria-labelledby={`${formId}-lines`}>
                <h3 id={`${formId}-lines`}>
                  {t("importRates.count", {
                    count: view.count,
                    changes: view.lines.filter((line) => line.change !== "same").length,
                  })}
                </h3>
                <table className="table">
                  <caption className="sr-only">{t("importRates.caption")}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{t("importRates.table.code")}</th>
                      <th scope="col">{t("importRates.table.name")}</th>
                      <th scope="col" className="num">
                        {t("importRates.table.rate")}
                      </th>
                      <th scope="col">{t("importRates.table.from")}</th>
                      <th scope="col">{t("importRates.table.change")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {view.lines.map((line) => (
                      <tr key={line.line}>
                        <td>{line.code}</td>
                        <td>{line.name}</td>
                        <td className="num">{percentText(t, line.rate, locale)}</td>
                        <td>{formatDate(line.from, locale)}</td>
                        <td>
                          <span
                            className={line.change === "same" ? "status" : "status status-positive"}
                          >
                            <Icon name={line.change === "same" ? "check" : "plus"} size={18} />
                            {t(CHANGE_WORDS[line.change])}
                          </span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            )}
            {view.problems.length > 0 && (
              <ul className="import-problems">
                {view.problems.map((found) => (
                  <li key={`${found.line}-${found.code}`}>
                    <Icon name="warning" size={18} />
                    {t("importRates.problem", {
                      line: found.line,
                      why: translateOr(t, `importRates.problem.${found.code}`, found.code),
                    })}
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
        <ProblemNote problem={problem ?? (preview.isError ? preview.error : null)} />
      </form>
      <footer>
        <button
          type="submit"
          form={formId}
          className="btn btn-primary"
          disabled={busy || !view?.complete || view.count === 0}
        >
          {t("importRates.import")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}
