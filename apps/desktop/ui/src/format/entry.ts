// Reading what a person types into a figure or a date, in their own locale's marks.
//
// Figures are worked exactly, with whole numbers, never with JavaScript's floating
// point: `0.1 + 0.2` is 0.30 here, not 0.30000000000000004.

// ---------------------------------------------------------------------------------------
// Figures
// ---------------------------------------------------------------------------------------

/** The marks a locale writes numbers with: `.` and `,` in English, `,` and `.` in German. */
export function numberMarks(locale: string): { decimal: string; group: string } {
  const parts = new Intl.NumberFormat(locale).formatToParts(12345.6);
  return {
    decimal: parts.find((part) => part.type === "decimal")?.value ?? ".",
    group: parts.find((part) => part.type === "group")?.value ?? ",",
  };
}

/** A whole number of smallest units as canonical decimal text: 5420n at 2 places is 54.20. */
export function canonical(minor: bigint, scale: number): string {
  const negative = minor < 0n;
  const digits = (negative ? -minor : minor).toString().padStart(scale + 1, "0");
  const whole = scale === 0 ? digits : digits.slice(0, -scale);
  const fraction = scale === 0 ? "" : `.${digits.slice(-scale)}`;
  return `${negative ? "-" : ""}${whole}${fraction}`;
}

/**
 * Canonical decimal text, such as the engine sends, as a whole number of smallest units.
 * Returns null if it has more places than `scale` allows, or is not a number.
 */
export function toMinor(decimal: string, scale: number): bigint | null {
  const match = /^([+-]?)(\d*)(?:\.(\d*))?$/.exec(decimal.trim());
  if (!match || (match[2] === "" && (match[3] ?? "") === "")) {
    return null;
  }
  const fraction = (match[3] ?? "").replace(/0+$/, "");
  if (fraction.length > scale) {
    return null;
  }
  const magnitude = BigInt(`${match[2] || "0"}${fraction.padEnd(scale, "0")}`);
  return match[1] === "-" ? -magnitude : magnitude;
}

/** The most smallest units the engine keeps a figure in. */
const MOST = 2n ** 63n - 1n;

/** Whether canonical decimal text is of more than the engine can keep, above nought or below. */
export function tooLarge(decimal: string, scale: number): boolean {
  const minor = toMinor(decimal, scale) ?? 0n;
  return minor > MOST || minor < -MOST;
}

/** An exact fraction, for working a sum someone typed. */
interface Rational {
  n: bigint;
  d: bigint;
}

const rational = (n: bigint, d = 1n): Rational => (d < 0n ? { n: -n, d: -d } : { n, d });

/**
 * Works out what a person typed into a figure: a number written with their locale's
 * marks, or a sum such as `12.50+3.20` or `(100-20)/4`. Returns canonical decimal text
 * at `scale` places, or null if it cannot be read. Only division can give more places
 * than the commodity has; its result is rounded half away from zero.
 */
export function evaluateFigure(text: string, scale: number, locale: string): string | null {
  const { decimal, group } = numberMarks(locale);
  const cleaned = text
    .replace(/[\s  ]/g, "")
    .split(group)
    .join("")
    .split(decimal)
    .join(".");
  if (cleaned === "") {
    return null;
  }

  // Anything that is not a number, an operator or a bracket leaves the tokens short.
  const tokens = cleaned.match(/\d+(?:\.\d*)?|\.\d+|[-+*/()]/g) ?? [];
  if (tokens.join("") !== cleaned) {
    return null;
  }
  let position = 0;
  const peek = () => tokens[position];

  // expression := term (('+' | '-') term)*
  // term       := factor (('*' | '/') factor)*
  // factor     := ('-' | '+') factor | number | '(' expression ')'
  function expression(): Rational | null {
    let left = term();
    while (left && (peek() === "+" || peek() === "-")) {
      const operator = tokens[position++];
      const right = term();
      if (!right) {
        return null;
      }
      left =
        operator === "+"
          ? rational(left.n * right.d + right.n * left.d, left.d * right.d)
          : rational(left.n * right.d - right.n * left.d, left.d * right.d);
    }
    return left;
  }
  function term(): Rational | null {
    let left = factor();
    while (left && (peek() === "*" || peek() === "/")) {
      const operator = tokens[position++];
      const right = factor();
      if (!right) {
        return null;
      }
      if (operator === "*") {
        left = rational(left.n * right.n, left.d * right.d);
      } else {
        if (right.n === 0n) {
          return null;
        }
        left = rational(left.n * right.d, left.d * right.n);
      }
    }
    return left;
  }
  function factor(): Rational | null {
    const token = tokens[position++];
    if (token === undefined) {
      return null;
    }
    if (token === "-" || token === "+") {
      const inner = factor();
      return inner && (token === "-" ? rational(-inner.n, inner.d) : inner);
    }
    if (token === "(") {
      const inner = expression();
      return tokens[position++] === ")" ? inner : null;
    }
    if (/^[\d.]/.test(token)) {
      const [whole = "", fraction = ""] = token.split(".");
      return rational(BigInt(`${whole || "0"}${fraction}`), 10n ** BigInt(fraction.length));
    }
    return null;
  }

  const result = expression();
  if (!result || position !== tokens.length) {
    return null;
  }
  // Round to the commodity's places, half away from zero.
  const scaled = result.n * 10n ** BigInt(scale);
  const magnitude = scaled < 0n ? -scaled : scaled;
  const rounded = (magnitude * 2n + result.d) / (2n * result.d);
  return canonical(scaled < 0n ? -rounded : rounded, scale);
}

/** Canonical decimal text as a person types it: the reader's decimal mark, no grouping. */
export function entryText(amount: string, locale: string): string {
  return amount.replace(".", numberMarks(locale).decimal);
}

/** A rate as decimal text, without the noughts a fixed number of places leaves at its end. */
function trimmed(decimal: string): string {
  return decimal.includes(".") ? decimal.replace(/0+$/, "").replace(/\.$/, "") : decimal;
}

/** A rate as typed, as decimal text: empty where the field is, and null where it is no rate,
 * which is more than nought. */
export function rateFrom(text: string, locale: string): string | null {
  if (text.trim() === "") {
    return "";
  }
  const read = evaluateFigure(text, 10, locale);
  return read === null || !/^[\d.]*[1-9][\d.]*$/.test(read) ? null : trimmed(read);
}

// ---------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------

type Part = "day" | "month" | "year";

/** The order a locale writes a numeric date in, and the mark between its parts. */
export function dateLayout(locale: string): { order: Part[]; separator: string } {
  const parts = new Intl.DateTimeFormat(locale, {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    timeZone: "UTC",
  }).formatToParts(Date.UTC(2026, 10, 17));
  const order = parts
    .map((part) => part.type)
    .filter((type): type is Part => type === "day" || type === "month" || type === "year");
  const separator = parts.find((part) => part.type === "literal")?.value ?? "/";
  return { order: order.length === 3 ? order : ["year", "month", "day"], separator };
}

const pad = (value: number, width = 2) => String(value).padStart(width, "0");

function iso(year: number, month: number, day: number): string | null {
  const date = new Date(Date.UTC(year, month - 1, day));
  if (
    date.getUTCFullYear() !== year ||
    date.getUTCMonth() !== month - 1 ||
    date.getUTCDate() !== day
  ) {
    return null;
  }
  return `${pad(year, 4)}-${pad(month)}-${pad(day)}`;
}

function partsOf(isoDate: string): [number, number, number] {
  const [year = 1970, month = 1, day = 1] = isoDate.split("-").map(Number);
  return [year, month, day];
}

/** A date written the way the reader's locale writes it: 11/17/2026, 17/11/2026, 17.11.2026. */
export function formatDate(isoDate: string, locale: string): string {
  const [year, month, day] = partsOf(isoDate);
  return new Intl.DateTimeFormat(locale, {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    timeZone: "UTC",
  }).format(Date.UTC(year, month - 1, day));
}

/**
 * Reads a date someone typed. ISO `2026-11-17` always works; otherwise the parts are read
 * in the locale's order, and any left off come from `reference`: `17` is the 17th of the
 * reference month, `17/11` the 17th of November in the reference year. A two-digit year
 * is in this century.
 */
export function parseDate(text: string, locale: string, reference: string): string | null {
  const trimmed = text.trim();
  const isoMatch = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(trimmed);
  if (isoMatch) {
    return iso(Number(isoMatch[1]), Number(isoMatch[2]), Number(isoMatch[3]));
  }
  const numbers = trimmed
    .split(/[^\d]+/)
    .filter(Boolean)
    .map(Number);
  if (numbers.length === 0 || numbers.length > 3) {
    return null;
  }
  const [refYear, refMonth] = partsOf(reference);
  const { order } = dateLayout(locale);
  // Without a year, the parts are the day and month in the locale's order.
  const used = numbers.length === 3 ? order : order.filter((part) => part !== "year");
  const value: Record<Part, number | undefined> = {
    day: undefined,
    month: undefined,
    year: undefined,
  };
  if (numbers.length === 1) {
    value.day = numbers[0];
  } else {
    used.forEach((part, index) => {
      value[part] = numbers[index];
    });
  }
  let year = value.year ?? refYear;
  if (value.year !== undefined && value.year < 100) {
    year = 2000 + value.year;
  }
  return iso(year, value.month ?? refMonth, value.day ?? 1);
}

/** The date `days` days after (or before) another. */
export function addDays(isoDate: string, days: number): string {
  const [year, month, day] = partsOf(isoDate);
  const date = new Date(Date.UTC(year, month - 1, day + days));
  return `${pad(date.getUTCFullYear(), 4)}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())}`;
}

/**
 * The day a moment was, by this computer's own calendar. The book keeps moments in UTC, where
 * an evening in New York is already the next day, so a day is never cut from their text.
 */
export function dayOf(moment: string | Date): string {
  const at = new Date(moment);
  return `${pad(at.getFullYear(), 4)}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`;
}

/** Today, by this computer's own calendar. */
export function today(): string {
  return dayOf(new Date());
}

/**
 * What a report converted, as its note words it: the currencies by code, the securities by how
 * many. `kind` says which there were.
 */
export function convertedOf(
  converted: readonly { code: string; kind: string }[],
  locale: string,
): { kind: "both" | "currencies" | "securities"; codes: string; count: number } {
  const currencies = converted.filter((commodity) => commodity.kind === "currency");
  const count = converted.length - currencies.length;
  return {
    kind: currencies.length === 0 ? "securities" : count === 0 ? "currencies" : "both",
    codes: listOf(
      currencies.map((commodity) => commodity.code),
      locale,
    ),
    count,
  };
}

/** Things in a list, as a sentence joins them: "EUR", "EUR and GBP", "EUR, GBP and NWT". */
export function listOf(items: readonly string[], locale: string): string {
  return new Intl.ListFormat(locale, { style: "long", type: "conjunction" }).format(items);
}
