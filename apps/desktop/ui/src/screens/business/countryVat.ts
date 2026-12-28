// What a page says of a document's VAT in the currency of the country it is due in, where the
// document is in another: the figure by the name it has on paper, with the rate it goes at, or
// why there is none.

import type { StatedVat, VatLeftOut } from "../../engine";
import { formatDecimal } from "../../format/amount";
import type { Translate } from "../../i18n";

/** The figure's name, as the paper has it: "VAT in EUR, at EUR 1 = USD 1.0841". */
export function countryVatName(t: Translate, vat: StatedVat, locale: string): string {
  const currency = vat.currency.code;
  return vat.rate === null
    ? t("invoice.countryVat", { currency })
    : t("invoice.countryVat.at", {
        currency,
        from: vat.rate.from,
        to: vat.rate.to,
        rate: formatDecimal(vat.rate.rate, locale).text,
      });
}

/**
 * Why a document leaves the figure out, given the code of its own currency; and for one still to
 * be issued, how its reader can be told all the same.
 */
export function vatLeftOutWords(
  t: Translate,
  vat: VatLeftOut,
  own: string,
  stillToIssue: boolean,
): string {
  const why = t("invoice.countryVat.leftOut", {
    why: vat.why,
    currency: vat.currency,
    keptIn: vat.keptIn,
    own,
  });
  return stillToIssue && vat.why !== "country_unknown"
    ? `${why} ${t("invoice.countryVat.byHand")}`
    : why;
}
