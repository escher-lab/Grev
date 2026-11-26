// The head every Investments page shares: its title, its actions and its tabs.

import { Link, useRouterState } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { Icon } from "../../components/Icon";
import type { PriceSourceView } from "../../engine";
import { formatDecimal } from "../../format/amount";
import { type MessageId, type Translate, useT } from "../../i18n";

export function InvestmentsHead(props: { actions?: ReactNode }) {
  const t = useT();
  const path = useRouterState({ select: (state) => state.location.pathname });
  return (
    <>
      <div className="page-head">
        <div>
          <h1>{t("investments.title")}</h1>
          <p>{t("investments.subtitle")}</p>
        </div>
        {props.actions && <div className="page-actions">{props.actions}</div>}
      </div>
      <nav className="tabs-line inbox-tabs" aria-label={t("investments.tabs")}>
        <Link
          to="/investments"
          activeOptions={{ exact: true, includeSearch: false }}
          aria-current={path === "/investments" ? "page" : undefined}
        >
          {t("investments.tab.holdings")}
        </Link>
        <Link
          to="/investments/securities"
          activeOptions={{ includeSearch: false }}
          aria-current={path === "/investments/securities" ? "page" : undefined}
        >
          {t("investments.tab.securities")}
        </Link>
        <Link
          to="/investments/prices"
          activeOptions={{ includeSearch: false }}
          aria-current={path.startsWith("/investments/prices") ? "page" : undefined}
        >
          {t("investments.tab.prices")}
        </Link>
      </nav>
    </>
  );
}

const SOURCE_WORDS: Record<PriceSourceView, MessageId> = {
  typed: "price.source.typed",
  file: "price.source.file",
  ecb: "price.source.ecb",
  eodhd: "price.source.eodhd",
  gnucash: "price.source.gnucash",
};

/** Where a price came from, in words. */
export function sourceWords(t: Translate, source: PriceSourceView): string {
  return t(SOURCE_WORDS[source]);
}

/** A price as the reader writes figures, with every place it has. */
export function priceText(price: string, locale: string): string {
  return formatDecimal(price, locale).text;
}

/** Said beside a price shown rounded: an icon and a word, never the colour alone. */
export function Rounded() {
  const t = useT();
  return (
    <span className="status" title={t("price.rounded.hint")}>
      <Icon name="warning" size={18} />
      {t("price.rounded")}
    </span>
  );
}
