// One security's or currency's prices, newest first, in one currency or all. A price can be
// added, changed or deleted here; a day's price from several sources shows the one taken first.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { useId, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import { type CommodityView, type PriceView, toEngineError } from "../../engine";
import { readerLocale, withUnit } from "../../format/amount";
import { formatDate, today } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { InvestmentsHead, priceText, Rounded, sourceWords } from "./InvestmentsHead";
import { type PriceDraft, PriceDrawer } from "./PriceDrawer";

const route = getRouteApi("/investments/prices/$commodity");

export function PriceHistoryScreen() {
  const { commodity } = route.useParams();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  const currencyId = useId();
  const currency = search.currency ?? "";
  const history = useQuery({
    queryKey: keys.priceHistory(commodity, currency),
    queryFn: () => engine.priceHistory({ commodity, ...(currency ? { currency } : {}) }),
  });
  const list = useQuery({ queryKey: keys.priceList, queryFn: () => engine.priceList() });
  const [announcement, announce] = useAnnouncement(commodity);
  const [editing, setEditing] = useState<PriceDraft | null>(null);
  const [deleting, setDeleting] = useState<PriceView | null>(null);
  const view = history.data;
  const code = view?.commodity.code ?? "";
  const isGone = history.isError && toEngineError(history.error).code === "commodity.not_found";

  // What a price can be in: the book's own currency and every other currency it holds.
  const currencies: CommodityView[] = [];
  if (list.data) {
    currencies.push(list.data.baseCurrency);
    for (const entry of list.data.entries) {
      if (entry.commodity.kind === "currency" && entry.commodity.id !== commodity) {
        currencies.push(entry.commodity);
      }
    }
  }

  async function remove(price: PriceView) {
    setDeleting(null);
    try {
      await engine.dispatch({ type: "deletePrices", ids: [price.id] });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      announce(t("priceHistory.deleted", { date: formatDate(price.date, locale) }));
    } catch (error) {
      problems.report(error);
    }
  }

  const newPrice = (): PriceDraft => ({
    date: today(),
    price: "",
    currency: currency || view?.prices[0]?.currency.id || list.data?.baseCurrency.id || "",
  });

  return (
    <main className="main">
      <div className="page investments-page">
        <ProblemBanner />
        <InvestmentsHead
          actions={
            <button
              type="button"
              className="btn"
              disabled={!view}
              onClick={() => setEditing(newPrice())}
            >
              <Icon name="plus" />
              {t("priceHistory.add")}
            </button>
          }
        />
        <p className="register-note" role="status">
          {announcement}
        </p>
        <p className="report-back">
          <Link to="/investments/prices">
            <Icon name="chevronLeft" />
            {t("priceHistory.back")}
          </Link>
        </p>

        {history.isError ? (
          <div
            className={isGone ? "banner banner-warning" : "banner banner-negative"}
            role={isGone ? "status" : "alert"}
          >
            <Icon name={isGone ? "warning" : "error"} />
            <span>{describeError(t, history.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <section aria-labelledby="price-history-title">
            <div className="group-head">
              <h2 id="price-history-title">{t("priceHistory.title", { code })}</h2>
              <p className="muted">{view.commodity.name}</p>
            </div>
            {view.currencies.length > 1 && (
              <div className="control-strip">
                <label className="report-control" htmlFor={currencyId}>
                  <span className="label">{t("priceHistory.currency")}</span>
                  <select
                    id={currencyId}
                    value={currency}
                    onChange={(event) =>
                      void navigate({
                        replace: true,
                        search: event.target.value ? { currency: event.target.value } : {},
                      })
                    }
                  >
                    <option value="">{t("priceHistory.currency.all")}</option>
                    {view.currencies.map((option) => (
                      <option key={option.id} value={option.id}>
                        {option.code}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            )}
            {view.prices.length === 0 ? (
              <p className="muted">{t("priceHistory.empty")}</p>
            ) : (
              <TableScroll>
                <table className="table">
                  <caption className="sr-only">{t("priceHistory.caption", { code })}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{t("priceHistory.column.date")}</th>
                      <th scope="col" className="num">
                        {t("priceHistory.column.price")}
                      </th>
                      <th scope="col">{t("priceHistory.column.source")}</th>
                      <th scope="col">
                        <span className="sr-only">{t("priceHistory.column.actions")}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {view.prices.map((price) => {
                      const date = formatDate(price.date, locale);
                      return (
                        <tr key={price.id} className="table-row-h">
                          <td>{date}</td>
                          <td className="num">
                            {withUnit(priceText(price.price, locale), price.currency.code)}
                            {!price.exact && <Rounded />}
                          </td>
                          <td>{sourceWords(t, price.source)}</td>
                          <td>
                            <div className="row-actions">
                              <button
                                type="button"
                                className="btn btn-icon"
                                aria-label={t("priceHistory.change", { date })}
                                title={t("priceHistory.change", { date })}
                                onClick={() =>
                                  setEditing({
                                    replaces: price.id,
                                    date: price.date,
                                    price: price.price,
                                    currency: price.currency.id,
                                  })
                                }
                              >
                                <Icon name="edit" />
                              </button>
                              <button
                                type="button"
                                className="btn btn-icon"
                                aria-label={t("priceHistory.delete", { date })}
                                title={t("priceHistory.delete", { date })}
                                onClick={() => setDeleting(price)}
                              >
                                <Icon name="trash" />
                              </button>
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </TableScroll>
            )}
          </section>
        )}
      </div>
      {view && (
        <PriceDrawer
          draft={editing}
          commodity={view.commodity}
          currencies={currencies}
          onClose={() => setEditing(null)}
          onDone={announce}
        />
      )}
      <ConfirmDialog
        isOpen={deleting !== null}
        title={t("priceHistory.confirm.title", {
          date: deleting ? formatDate(deleting.date, locale) : "",
        })}
        body={t("priceHistory.confirm.body")}
        confirmLabel={t("priceHistory.confirm.delete")}
        cancelLabel={t("priceHistory.confirm.keep")}
        onConfirm={() => deleting && void remove(deleting)}
        onCancel={() => setDeleting(null)}
      />
    </main>
  );
}
