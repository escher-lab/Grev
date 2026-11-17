// The register's date field, which reads what was typed in the reader's own locale.

import { type KeyboardEvent, type Ref, useRef, useState } from "react";
import { addDays, formatDate, parseDate, today } from "../../format/entry";

/**
 * A date, typed the way the reader's locale writes one: `11/17/2026`, `17/11/2026`. Parts
 * left off come from the date already there, so `20` is the 20th of the same month. As in
 * GnuCash, `+` and `-` step a whole date a day forward or back, and `t` makes it today.
 */
export function DateField(props: {
  label: string;
  initial: string;
  locale: string;
  onChange: (iso: string) => void;
  /** Says whether what is typed can be read as a date. */
  onValidity: (valid: boolean) => void;
  describedBy?: string;
  inputRef?: Ref<HTMLInputElement>;
}) {
  const { locale } = props;
  const [text, setText] = useState(() => formatDate(props.initial, locale));
  const [invalid, setInvalid] = useState(false);
  // Parts left off are taken from the last date that was whole.
  const reference = useRef(props.initial);

  function take(iso: string) {
    reference.current = iso;
    setText(formatDate(iso, locale));
    setInvalid(false);
    props.onValidity(true);
    props.onChange(iso);
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.ctrlKey || event.metaKey || event.altKey) {
      return;
    }
    const current = parseDate(text, locale, reference.current);
    // Only a whole date steps; otherwise `-` may be the mark between its parts.
    const whole = current !== null && text.split(/\D+/).filter(Boolean).length === 3;
    let next: string | null = null;
    if ((event.key === "+" || event.key === "=") && whole) {
      next = addDays(current, 1);
    } else if ((event.key === "-" || event.key === "_") && whole) {
      next = addDays(current, -1);
    } else if (event.key === "t" || event.key === "T") {
      next = today();
    }
    if (next !== null) {
      event.preventDefault();
      take(next);
    }
  }

  return (
    <input
      ref={props.inputRef}
      type="text"
      className="cell-input"
      aria-label={props.label}
      aria-invalid={invalid || undefined}
      aria-describedby={props.describedBy}
      autoComplete="off"
      spellCheck={false}
      value={text}
      onKeyDown={onKeyDown}
      onChange={(event) => {
        const typed = event.target.value;
        setText(typed);
        const parsed = parseDate(typed, locale, reference.current);
        setInvalid(parsed === null);
        props.onValidity(parsed !== null);
        if (parsed !== null) {
          props.onChange(parsed);
        }
      }}
      onBlur={() => {
        const parsed = parseDate(text, locale, reference.current);
        if (parsed !== null) {
          take(parsed);
        }
      }}
    />
  );
}
