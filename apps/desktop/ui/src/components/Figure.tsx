// A figure as the reader's locale writes it.

import type { CommodityView } from "../engine";
import { formatAmount, readerLocale } from "../format/amount";
import { useT } from "../i18n";

/**
 * A figure. A negative one is printed in brackets and in the negative colour, and read
 * aloud as "minus", so its sign never rests on colour or on punctuation alone.
 */
export function Figure(props: {
  amount: string;
  commodity: CommodityView;
  withSymbol?: boolean;
  showCode?: boolean;
}) {
  const t = useT();
  const shown = formatAmount(props.amount, props.commodity, {
    locale: readerLocale(),
    withSymbol: props.withSymbol ?? false,
  });
  const code = props.showCode ? ` ${props.commodity.code}` : "";
  if (!shown.negative) {
    return (
      <>
        {shown.text}
        {code}
      </>
    );
  }
  return (
    <span className="neg">
      <span aria-hidden="true">
        {shown.text}
        {code}
      </span>
      <span className="sr-only">
        {t("amount.negative", { amount: shown.magnitude })}
        {code}
      </span>
    </span>
  );
}
