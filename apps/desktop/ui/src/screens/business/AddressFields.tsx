// A postal address's fields: the street lines, then postcode, town, region and country.

import { useId } from "react";
import type { AddressInput } from "../../engine";
import { useT } from "../../i18n";

/**
 * An address as it is written on an envelope: its street lines, its town's line as the
 * country writes it ("Seattle, WA 98101" in the United States and Canada, "10115 Berlin"
 * elsewhere), and its country.
 */
export function addressLines(address: AddressInput): string[] {
  const joined = (parts: string[], between: string) =>
    parts.filter((part) => part !== "").join(between);
  const country = address.country.toUpperCase();
  const town =
    country === "US" || country === "CA"
      ? joined([joined([address.city, address.region], ", "), address.postcode], " ")
      : joined([joined([address.postcode, address.city], " "), address.region], ", ");
  return [...address.lines.split("\n"), town, address.country]
    .map((line) => line.trim())
    .filter((line) => line !== "");
}

export function AddressFields(props: {
  value: AddressInput;
  onChange: (address: AddressInput) => void;
}) {
  const t = useT();
  const ids = {
    lines: useId(),
    postcode: useId(),
    city: useId(),
    region: useId(),
    country: useId(),
  };
  const change = (patch: Partial<AddressInput>) => props.onChange({ ...props.value, ...patch });
  return (
    <>
      <div className="field">
        <label htmlFor={ids.lines}>{t("address.lines")}</label>
        <textarea
          id={ids.lines}
          rows={2}
          spellCheck={false}
          aria-describedby={`${ids.lines}-hint`}
          value={props.value.lines}
          onChange={(event) => change({ lines: event.target.value })}
        />
        <span id={`${ids.lines}-hint`} className="field-hint">
          {t("address.lines.hint")}
        </span>
      </div>
      <div className="trade-row">
        <div className="field">
          <label htmlFor={ids.postcode}>{t("address.postcode")}</label>
          <input
            id={ids.postcode}
            type="text"
            autoComplete="off"
            spellCheck={false}
            value={props.value.postcode}
            onChange={(event) => change({ postcode: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor={ids.city}>{t("address.city")}</label>
          <input
            id={ids.city}
            type="text"
            autoComplete="off"
            spellCheck={false}
            value={props.value.city}
            onChange={(event) => change({ city: event.target.value })}
          />
        </div>
      </div>
      <div className="trade-row">
        <div className="field">
          <label htmlFor={ids.region}>{t("address.region")}</label>
          <input
            id={ids.region}
            type="text"
            autoComplete="off"
            spellCheck={false}
            value={props.value.region}
            onChange={(event) => change({ region: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor={ids.country}>{t("address.country")}</label>
          <input
            id={ids.country}
            type="text"
            autoComplete="off"
            spellCheck={false}
            maxLength={2}
            aria-describedby={`${ids.country}-hint`}
            value={props.value.country}
            onChange={(event) => change({ country: event.target.value.toUpperCase() })}
          />
          <span id={`${ids.country}-hint`} className="field-hint">
            {t("address.country.hint")}
          </span>
        </div>
      </div>
    </>
  );
}
