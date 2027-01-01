// Every security and currency besides the book's own, each with its latest price: where it came
// from, on what day, and how many the book holds. Each opens its history. Prices can be brought
// in from a file, and fetched from the internet where the app can.

import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { PriceListEntry } from "../../engine";
import { readerLocale, withUnit } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { FetchDrawer } from "./FetchDrawer";
import { ImportPricesDrawer } from "./ImportPricesDrawer";
import { InvestmentsHead, priceText, Rounded, sourceWords } from "./InvestmentsHead";

export function PricesScreen() {
  const engine = useEngine();
  const t = useT();
  const list = useQuery({ queryKey: keys.priceList, queryFn: () => engine.priceList() });
  const [announcement, announce] = useAnnouncement();
  const [importing, setImporting] = useState(false);
  const [fetching, setFetching] = useState(false);
  // Null where prices cannot be fetched here, and then nothing offers to.
  const fetchable = useQuery({
    queryKey: keys.fetchSettings,
    queryFn: () => engine.fetchSettings(),
  });
  const entries = list.data?.entries ?? [];
  const sources = new Set(entries.map((entry) => entry.latest?.source));

  return (
    <main className="main">
      <div className="page investments-page">
        <ProblemBanner />
        <InvestmentsHead
          actions={
            <>
              {fetchable.data && (
                <button type="button" className="btn" onClick={() => setFetching(true)}>
                  <Icon name="internet" />
                  {t("prices.fetch")}
                </button>
              )}
              <button type="button" className="btn" onClick={() => setImporting(true)}>
                <Icon name="upload" />
                {t("prices.import")}
              </button>
            </>
          }
        />
        <p className="register-note" role="status">
          {announcement}
        </p>

        {list.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, list.error)}</span>
          </div>
        ) : !list.data ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : entries.length === 0 ? (
          <div className="card pattern-blocks">
            <div className="empty">
              <h2>{t("prices.empty.title")}</h2>
              <p>{t("prices.empty.body")}</p>
              <Link to="/investments" className="btn btn-primary">
                <Icon name="plus" />
                {t("securities.add")}
              </Link>
            </div>
          </div>
        ) : (
          <TableScroll>
            <table className="table">
              <caption className="sr-only">{t("prices.caption")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("prices.column.commodity")}</th>
                  <th scope="col">{t("prices.column.exchange")}</th>
                  <th scope="col" className="num">
                    {t("prices.column.latest")}
                  </th>
                  <th scope="col">{t("prices.column.date")}</th>
                  <th scope="col">{t("prices.column.source")}</th>
                  <th scope="col" className="num">
                    {t("prices.column.count")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {entries.map((entry) => (
                  <PriceRow key={entry.commodity.id} entry={entry} />
                ))}
              </tbody>
            </table>
            {(sources.has("ecb") || sources.has("eodhd")) && (
              <p className="field-hint prices-attribution">
                {[
                  sources.has("ecb") ? t("prices.attribution.ecb") : "",
                  sources.has("eodhd") ? t("prices.attribution.eodhd") : "",
                ]
                  .filter(Boolean)
                  .join(" ")}
              </p>
            )}
          </TableScroll>
        )}
      </div>
      <FetchDrawer
        isOpen={fetching}
        onClose={() => setFetching(false)}
        onDone={(text) => announce(text)}
      />
      <ImportPricesDrawer
        open={importing}
        onClose={() => setImporting(false)}
        onImported={(text) => {
          announce(text);
          setImporting(false);
        }}
      />
    </main>
  );
}

function PriceRow({ entry }: { entry: PriceListEntry }) {
  const t = useT();
  const locale = readerLocale();
  const latest = entry.latest;
  return (
    <tr className="table-row-h">
      <td className="col-words">
        <Link
          to="/investments/prices/$commodity"
          params={{ commodity: entry.commodity.id }}
          aria-label={t("prices.open", { code: entry.commodity.code })}
        >
          {entry.commodity.code}
        </Link>{" "}
        <span className="muted">{entry.commodity.name}</span>
      </td>
      <td>{entry.exchange}</td>
      <td className="num">
        {latest ? (
          <>
            {withUnit(priceText(latest.price, locale), latest.currency.code)}
            {!latest.exact && <Rounded />}
          </>
        ) : (
          <span className="muted">{t("prices.none")}</span>
        )}
      </td>
      <td>{latest ? formatDate(latest.date, locale) : ""}</td>
      <td className="col-words">{latest ? sourceWords(t, latest.source) : ""}</td>
      <td className="num">{entry.count.toLocaleString(locale)}</td>
    </tr>
  );
}
