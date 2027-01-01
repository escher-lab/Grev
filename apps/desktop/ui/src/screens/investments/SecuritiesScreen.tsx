// The securities the book knows: each with where it is listed, the accounts that hold it, and
// its latest price. A security is added or changed in a drawer.

import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { SecurityView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { InvestmentsHead, priceText } from "./InvestmentsHead";
import { type SecurityDraft, SecurityDrawer, securityDraftOf } from "./SecurityDrawer";
import { SettingsDrawer } from "./SettingsDrawer";

const NEW_SECURITY: SecurityDraft = {
  code: "",
  name: "",
  exchange: "",
  places: "4",
  identifier: "",
  quoteSymbol: "",
  quoteCurrency: "",
  fetch: false,
};

export function SecuritiesScreen() {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const securities = useQuery({ queryKey: keys.securities, queryFn: () => engine.securities() });
  const [announcement, announce] = useAnnouncement();
  const [editing, setEditing] = useState<SecurityDraft | null>(null);
  const [settings, setSettings] = useState(false);
  const list = securities.data?.securities ?? [];

  return (
    <main className="main">
      <div className="page investments-page">
        <ProblemBanner />
        <InvestmentsHead
          actions={
            <>
              <button type="button" className="btn" onClick={() => setSettings(true)}>
                <Icon name="settings" />
                {t("investments.settings")}
              </button>
              <button type="button" className="btn" onClick={() => setEditing(NEW_SECURITY)}>
                <Icon name="plus" />
                {t("securities.add")}
              </button>
            </>
          }
        />
        <p className="register-note" role="status">
          {announcement}
        </p>

        {securities.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, securities.error)}</span>
          </div>
        ) : !securities.data ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : list.length === 0 ? (
          <div className="card pattern-blocks">
            <div className="empty">
              <h2>{t("securities.empty.title")}</h2>
              <p>{t("securities.empty.body")}</p>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => setEditing(NEW_SECURITY)}
              >
                <Icon name="plus" />
                {t("securities.add")}
              </button>
            </div>
          </div>
        ) : (
          <TableScroll>
            <table className="table">
              <caption className="sr-only">{t("securities.caption")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("securities.column.symbol")}</th>
                  <th scope="col">{t("securities.column.name")}</th>
                  <th scope="col">{t("securities.column.exchange")}</th>
                  <th scope="col" className="num">
                    {t("securities.column.latest")}
                  </th>
                  <th scope="col">{t("securities.column.heldIn")}</th>
                  <th scope="col">
                    <span className="sr-only">{t("securities.column.actions")}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {list.map((security) => (
                  <SecurityRow
                    key={security.commodity.id}
                    security={security}
                    locale={locale}
                    onEdit={() => setEditing(securityDraftOf(security))}
                  />
                ))}
              </tbody>
            </table>
          </TableScroll>
        )}
      </div>
      <SecurityDrawer draft={editing} onClose={() => setEditing(null)} onDone={announce} />
      <SettingsDrawer isOpen={settings} onClose={() => setSettings(false)} onDone={announce} />
    </main>
  );
}

function SecurityRow(props: { security: SecurityView; locale: string; onEdit: () => void }) {
  const t = useT();
  const { security, locale } = props;
  const latest = security.latest;
  return (
    <tr className="table-row-h">
      <td>
        <Link
          to="/investments/prices/$commodity"
          params={{ commodity: security.commodity.id }}
          aria-label={t("prices.open", { code: security.commodity.code })}
        >
          {security.commodity.code}
        </Link>
      </td>
      <td className="col-words">{security.commodity.name}</td>
      <td>{security.exchange}</td>
      <td className="num">
        {latest ? (
          t("securities.priceOn", {
            price: priceText(latest.price, locale),
            currency: latest.currency.code,
            date: formatDate(latest.date, locale),
          })
        ) : (
          <span className="muted">{t("securities.noPrice")}</span>
        )}
      </td>
      <td>
        {security.accounts.length === 0 ? (
          <span className="muted">{t("securities.notHeld")}</span>
        ) : (
          security.accounts.map((account) => (
            <Link
              key={account.id}
              to="/account/$accountId"
              params={{ accountId: account.id }}
              className="security-holder"
            >
              {account.path}
            </Link>
          ))
        )}
      </td>
      <td>
        <div className="row-actions">
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("securities.edit", { code: security.commodity.code })}
            title={t("securities.edit", { code: security.commodity.code })}
            onClick={props.onEdit}
          >
            <Icon name="edit" />
          </button>
        </div>
      </td>
    </tr>
  );
}
