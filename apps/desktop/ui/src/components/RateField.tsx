// A field for a rate: what one unit of a currency is worth in another, where money or a
// document is in the one and an account it goes to is in the other. Left empty, the price
// list's rate on the day is used.

import { useId, useState } from "react";
import { readerLocale } from "../format/amount";
import { rateFrom } from "../format/entry";
import { useT } from "../i18n";

export function RateField(props: {
  /** The code of the currency one unit of which the rate is for. */
  from: string;
  /** The code of the currency it is worth so much in. */
  to: string;
  /** What the field shows: the rate as typed, or as proposed. */
  value: string;
  onChange: (text: string) => void;
}) {
  const t = useT();
  const id = useId();
  const [left, setLeft] = useState(false);
  // Many a rate begins with nought, so one is only said to be wrong once its field is left.
  const invalid = left && rateFrom(props.value, readerLocale()) === null;
  return (
    <div className="field">
      <label htmlFor={id}>{t("rate.label")}</label>
      <input
        id={id}
        type="text"
        inputMode="decimal"
        autoComplete="off"
        spellCheck={false}
        aria-invalid={invalid || undefined}
        aria-describedby={`${id}-hint`}
        value={props.value}
        onChange={(event) => {
          setLeft(false);
          props.onChange(event.target.value);
        }}
        onBlur={() => setLeft(true)}
      />
      <span id={`${id}-hint`} className={invalid ? "field-error" : "field-hint"}>
        {invalid ? t("rate.invalid") : t("rate.hint", { from: props.from, to: props.to })}
      </span>
    </div>
  );
}
