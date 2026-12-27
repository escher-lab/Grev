// The kinds of problem a check of a book can find, in words: what each is, what to do about it, and
// where it was found. The engine's own English is for logs; it stands in here only for a kind that
// this has no words for, or for one whose particulars could not be read out of a damaged book.

import type { ProblemExample, ProblemGroup } from "../../engine";
import { formatDecimal, formatMoment } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeAction, type Translate, translateOr } from "../../i18n";

interface Kind {
  /** Whether it means that the book is not as Grev left it, so that a copy from before is the way
   * to mend it. The others lose nothing, or can be put right in the book. */
  grave: boolean;
  /** The particulars its sentence cannot do without. */
  needs: readonly string[];
}

/** Every kind, by its code without the `verify.` before it. */
export const KINDS: Readonly<Record<string, Kind>> = {
  damaged: { grave: true, needs: ["detail"] },
  broken_reference: { grave: true, needs: ["table", "refers_to"] },
  unbalanced: { grave: true, needs: ["date", "imbalance", "code"] },
  no_splits: { grave: true, needs: ["date"] },
  history_altered: { grave: true, needs: ["at", "command"] },
  history_unlinked: { grave: true, needs: ["at", "command"] },
  history_unsealed: { grave: true, needs: ["at", "command"] },
  open_change_set: { grave: true, needs: [] },
  balance_out_of_step: { grave: true, needs: ["account", "kept", "actual", "code"] },
  month_out_of_step: { grave: true, needs: ["account", "month", "kept", "actual", "code"] },
  open_item_out_of_step: { grave: true, needs: ["date", "account"] },
  reconciled_split_astray: { grave: false, needs: ["date", "account"] },
  allocation_exceeds: { grave: false, needs: ["date", "account"] },
  allocation_mismatch: { grave: false, needs: ["name", "date"] },
  original_missing: { grave: false, needs: ["file_name"] },
  original_wrong_size: { grave: false, needs: ["file_name"] },
  original_altered: { grave: false, needs: ["file_name"] },
  document_astray: { grave: false, needs: ["table", "account", "date"] },
  document_figures: { grave: false, needs: ["number"] },
  number_missing: { grave: false, needs: ["number", "series"] },
  price_not_reduced: { grave: false, needs: ["of", "date", "currency"] },
  price_source_unknown: { grave: false, needs: ["of", "date", "currency", "source"] },
  price_not_in_currency: { grave: false, needs: ["of", "date", "currency"] },
  rate_not_reduced: { grave: false, needs: ["name"] },
  lots_out_of_step: { grave: false, needs: ["account", "kept", "actual", "code"] },
};

export interface DescribedProblem {
  grave: boolean;
  title: string;
  /** What it means, and what to do. Empty for a kind this has no words for. */
  advice: string;
  /** Where it was found: the first of the places. */
  places: string[];
  /** How many more there are. */
  more: number;
}

export function describeProblem(
  t: Translate,
  group: ProblemGroup,
  locale: string,
): DescribedProblem {
  const name = group.code.replace(/^verify\./, "");
  const kind = KINDS[name];
  const count = { count: group.count };
  return {
    grave: kind?.grave ?? true,
    title: translateOr(t, `problem.${name}`, t("problem.unknown", count), count),
    advice: translateOr(t, `problem.${name}.advice`, "", count),
    // One that says nothing about where it is has said everything in its title.
    places:
      kind?.needs.length === 0
        ? []
        : group.examples.map((example) => placeOf(t, name, kind, example, locale)),
    more: group.count - group.examples.length,
  };
}

function placeOf(
  t: Translate,
  name: string,
  kind: Kind | undefined,
  example: ProblemExample,
  locale: string,
): string {
  const { details } = example;
  if (kind === undefined || kind.needs.some((need) => !details[need])) {
    return example.message;
  }
  // Every word a sentence may use, as the reader writes dates and figures.
  const words: Record<string, string> = { description: "", year: "", title: "", ...details };
  const put = (key: string, write: (value: string) => string) => {
    const value = details[key];
    if (value) {
      words[key] = write(value);
    }
  };
  put("date", (date) => formatDate(date, locale));
  put("at", (at) => formatMoment(at, locale));
  put("month", (month) => monthWords(month, locale));
  for (const amount of ["imbalance", "kept", "actual"]) {
    put(amount, (figure) => signed(t, figure, locale));
  }
  if (details.command) {
    words.action = describeAction(t, { command: details.command, detail: details.detail ?? "" });
  }
  words.described = String(words.description !== "");
  words.titled = String(words.title !== "" && words.title !== details.file_name);
  words.dated = String(words.year !== "");
  return translateOr(t, `problem.${name}.place`, example.message, words);
}

/** A figure in the middle of a sentence, where brackets would not be read as minus. */
function signed(t: Translate, figure: string, locale: string): string {
  const shown = formatDecimal(figure, locale);
  return shown.negative ? t("amount.negative", { amount: shown.magnitude }) : shown.text;
}

/** A month as the engine names it, `2026-12`, in words. */
function monthWords(month: string, locale: string): string {
  const [year = 0, number = 1] = month.split("-").map(Number);
  return new Intl.DateTimeFormat(locale, {
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  }).format(Date.UTC(year, number - 1));
}
