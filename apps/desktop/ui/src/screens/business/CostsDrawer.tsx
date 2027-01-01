// Costs to charge on: what bills and expense vouchers spent for a customer, waiting to go on
// their next invoice. Each one chosen becomes a line of the draft, at what it cost or with a
// markup, and the line names the cost it charges, so nothing is charged twice. Deleting the
// draft, or taking the line off it, frees the cost again.

import { useQuery } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { CostToCharge, InvoicePage } from "../../engine";
import { formatQuantity, readerLocale, withUnit } from "../../format/amount";
import { describeError, useT } from "../../i18n";
import { DrawerHead, decimalOf, ProblemNote, SideDrawer } from "./parts";

export function CostsDrawer(props: {
  /** The draft invoice the costs go on; null while the drawer is shut. */
  view: InvoicePage | null;
  onClose: () => void;
  /** Saves the draft with the costs chosen added; gives back what stopped it, or null. */
  onAdd: (costs: CostToCharge[]) => Promise<unknown>;
}) {
  return (
    <SideDrawer isOpen={props.view !== null} onClose={props.onClose} wide>
      {props.view && <CostsForm view={props.view} onClose={props.onClose} onAdd={props.onAdd} />}
    </SideDrawer>
  );
}

function CostsForm(props: {
  view: InvoicePage;
  onClose: () => void;
  onAdd: (costs: CostToCharge[]) => Promise<unknown>;
}) {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const markupId = useId();
  const { view } = props;
  const costs = useQuery({
    queryKey: keys.costs(view.contact.id, view.currency.code),
    queryFn: () => engine.costsToCharge({ contact: view.contact.id, currency: view.currency.code }),
  });
  // Every cost is chosen to begin with: each is what the customer is to be charged.
  const [left, setLeft] = useState<ReadonlySet<string>>(new Set());
  const [markup, setMarkup] = useState("");
  const [typing, setTyping] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const listed = costs.data?.costs ?? [];
  const chosen = listed.filter((cost) => !left.has(cost.line));

  const toggle = (line: string, on: boolean) =>
    setLeft((current) => {
      const next = new Set(current);
      if (on) {
        next.delete(line);
      } else {
        next.add(line);
      }
      return next;
    });

  async function add(event: FormEvent) {
    event.preventDefault();
    const percent = decimalOf(markup, locale);
    if (percent === null || percent.startsWith("-")) {
      setTyping(t("costs.markup.invalid"));
      return;
    }
    setTyping(null);
    setProblem(null);
    setBusy(true);
    const stopped = await props.onAdd(chosen.map((cost) => ({ line: cost.line, markup: percent })));
    setBusy(false);
    if (stopped === null) {
      props.onClose();
    } else {
      setProblem(stopped);
    }
  }

  return (
    <>
      <DrawerHead title={t("costs.title")} onClose={props.onClose} />
      <form id={formId} className="body" onSubmit={add}>
        <p>{t("costs.intro", { name: view.contact.name })}</p>
        {costs.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, costs.error)}</span>
          </div>
        ) : !costs.data ? (
          <p role="status">{t("costs.working")}</p>
        ) : listed.length === 0 ? (
          <p className="muted">{t("costs.none", { name: view.contact.name })}</p>
        ) : (
          <>
            <TableScroll>
              <table className="table costs-table">
                <caption className="sr-only">{t("costs.caption")}</caption>
                <thead>
                  <tr>
                    <th scope="col">{t("costs.column.add")}</th>
                    <th scope="col">{t("costs.column.from")}</th>
                    <th scope="col">{t("costs.column.description")}</th>
                    <th scope="col">{t("costs.column.job")}</th>
                    <th scope="col" className="num">
                      {t("costs.column.quantity")}
                    </th>
                    <th scope="col" className="num">
                      {t("costs.column.cost")}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {listed.map((cost) => (
                    <tr key={cost.line} aria-selected={!left.has(cost.line)}>
                      <td>
                        <label className="inbox-check">
                          <input
                            type="checkbox"
                            aria-label={t("costs.choose", {
                              description: cost.description,
                              bill: cost.bill.number,
                            })}
                            checked={!left.has(cost.line)}
                            onChange={(event) => toggle(cost.line, event.target.checked)}
                          />
                        </label>
                      </td>
                      <td>
                        <span className="invoice-number">{cost.bill.number}</span>
                        <span className="muted costs-supplier">{cost.supplierName}</span>
                      </td>
                      <td>{cost.description}</td>
                      <td>{cost.job ? `${cost.job.number} ${cost.job.name}` : ""}</td>
                      <td className="num">
                        {withUnit(formatQuantity(cost.quantity, locale), cost.unit)}
                      </td>
                      <td className="num">
                        <Figure amount={cost.net} commodity={cost.currency} />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </TableScroll>
            {view.costsElsewhere > 0 && (
              <p className="muted">{t("costs.elsewhere", { count: view.costsElsewhere })}</p>
            )}
            <div className="field">
              <label htmlFor={markupId}>{t("costs.markup")}</label>
              <input
                id={markupId}
                type="text"
                inputMode="decimal"
                className="invoice-percent"
                aria-describedby={`${markupId}-hint`}
                spellCheck={false}
                value={markup}
                onChange={(event) => setMarkup(event.target.value)}
              />
              {typing === null ? (
                <span id={`${markupId}-hint`} className="field-hint">
                  {t("costs.markup.hint")}
                </span>
              ) : (
                <span id={`${markupId}-hint`} className="field-error" role="alert">
                  {typing}
                </span>
              )}
            </div>
          </>
        )}
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button
          type="submit"
          form={formId}
          className="btn btn-primary"
          disabled={busy || chosen.length === 0}
        >
          <Icon name="plus" />
          {t("costs.go", { count: chosen.length })}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}
