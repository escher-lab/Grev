// Small conveniences for choosing a currency.

import type { CurrencyChoice } from "../engine";

/** The currency most people in a region keep their books in, by ISO region code. */
const BY_REGION: Record<string, string> = {
  AE: "AED",
  AR: "ARS",
  AU: "AUD",
  BH: "BHD",
  BR: "BRL",
  CA: "CAD",
  CH: "CHF",
  CL: "CLP",
  CN: "CNY",
  CO: "COP",
  CZ: "CZK",
  DK: "DKK",
  EG: "EGP",
  GB: "GBP",
  HK: "HKD",
  HU: "HUF",
  ID: "IDR",
  IL: "ILS",
  IN: "INR",
  IS: "ISK",
  JP: "JPY",
  KE: "KES",
  KR: "KRW",
  KW: "KWD",
  MX: "MXN",
  MY: "MYR",
  NG: "NGN",
  NO: "NOK",
  NZ: "NZD",
  PH: "PHP",
  PL: "PLN",
  RO: "RON",
  SA: "SAR",
  SE: "SEK",
  SG: "SGD",
  TH: "THB",
  TR: "TRY",
  TW: "TWD",
  UA: "UAH",
  US: "USD",
  VN: "VND",
  ZA: "ZAR",
};

const EURO_REGIONS = [
  "AT",
  "BE",
  "BG",
  "CY",
  "DE",
  "EE",
  "ES",
  "FI",
  "FR",
  "GR",
  "HR",
  "IE",
  "IT",
  "LT",
  "LU",
  "LV",
  "MT",
  "NL",
  "PT",
  "SI",
  "SK",
];
for (const region of EURO_REGIONS) {
  BY_REGION[region] = "EUR";
}

/**
 * A sensible first choice of currency for a reader's locale, from the ones on offer.
 * Only a starting point: the reader always sees and can change it.
 */
export function likelyCurrency(locale: string, choices: readonly CurrencyChoice[]): string {
  let region: string | undefined;
  try {
    region = new Intl.Locale(locale).maximize().region;
  } catch {
    region = undefined;
  }
  const guess = region ? BY_REGION[region] : undefined;
  const offered = (code: string | undefined) => choices.some((choice) => choice.code === code);
  if (guess && offered(guess)) {
    return guess;
  }
  return offered("USD") ? "USD" : (choices[0]?.code ?? "USD");
}

/** A currency's name in the reader's language, falling back to the engine's English. */
export function currencyName(locale: string, choice: CurrencyChoice): string {
  try {
    return new Intl.DisplayNames([locale], { type: "currency" }).of(choice.code) ?? choice.name;
  } catch {
    return choice.name;
  }
}
