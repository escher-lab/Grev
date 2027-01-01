// Words in a list that shows them in full, however narrow its column: they wrap, but only where
// that reads well.

import { Fragment, type ReactNode } from "react";

/** After a colon or a slash in a path, but not between two of them, nor within a date or a time. */
const AFTER_A_PART = /(?<=[:\\/])(?![:\\/])(?<!\d[:\\/](?=\d))/;

/**
 * An account's path or a folder's, or words that hold one, free to break after each colon or slash
 * rather than in the middle of a name.
 */
export function WithPath(props: { text: string }) {
  return props.text.split(AFTER_A_PART).map((part, at) => (
    // biome-ignore lint/suspicious/noArrayIndexKey: a path's parts keep their order.
    <Fragment key={at}>
      {at > 0 && <wbr />}
      {part}
    </Fragment>
  ));
}

/**
 * Words that hold documents' numbers, or the dates of what has none, in the order given, with
 * each kept on one line: broken at its hyphens, INV-2026-0004 would read as three. The words
 * around them may still wrap.
 */
export function WithNumbers(props: { text: string; numbers: readonly string[] }) {
  const pieces: ReactNode[] = [];
  let from = 0;
  for (const number of props.numbers) {
    const at = number === "" ? -1 : props.text.indexOf(number, from);
    if (at >= 0) {
      pieces.push(
        props.text.slice(from, at),
        <span key={at} className="number-whole">
          {number}
        </span>,
      );
      from = at + number.length;
    }
  }
  return (
    <>
      {pieces}
      {props.text.slice(from)}
    </>
  );
}
