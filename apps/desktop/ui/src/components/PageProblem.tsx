// A page that cannot be shown: what it is about is no longer in the book, or could not be read. It
// says why, and has a heading like every page, by which a screen reader finds its way.

import type { ReactNode } from "react";
import { Icon } from "./Icon";

export function PageProblem(props: {
  /** What the page is of, such as "Account". */
  title: string;
  /** Whether it is gone, which is nobody's mistake. */
  gone?: boolean;
  /** Why it cannot be shown. */
  children: ReactNode;
}) {
  return (
    <>
      <div className="page-head">
        <h1>{props.title}</h1>
      </div>
      {props.gone ? (
        <div className="banner banner-warning" role="status">
          <Icon name="warning" />
          <span>{props.children}</span>
        </div>
      ) : (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{props.children}</span>
        </div>
      )}
    </>
  );
}
