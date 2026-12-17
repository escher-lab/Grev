// Words in a list that shows them in full, however narrow its column: they wrap, but only where
// that reads well.

import { Fragment, type ReactNode } from "react";

/**
 * An account's path, or words that hold one, free to break after each colon rather than in the
 * middle of a name.
 */
export function WithPath(props: { text: string }) {
  const parts = props.text.split(":");
  return parts.map((part, at) => (
    // biome-ignore lint/suspicious/noArrayIndexKey: a path's parts keep their order.
    <Fragment key={at}>
      {part}
      {at < parts.length - 1 && (
        <>
          :<wbr />
        </>
      )}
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
