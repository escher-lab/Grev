// The sections of an open book, in the ink bar: their names side by side, or one menu where those
// would take three rows or more. That is so in a small window, and in any other once its words are
// large enough.

import { Link, useNavigate, useRouterState } from "@tanstack/react-router";
import { Button, Menu, MenuItem, MenuTrigger, Popover } from "react-aria-components";
import { Icon } from "../components/Icon";
import { useMediaQuery } from "../components/useMediaQuery";
import type { BookView } from "../engine";
import { readerLocale } from "../format/amount";
import { type MessageId, useT } from "../i18n";

/** Where two rows no longer hold every name, with some room for the counts on three of them to grow.
 * The window the app opens in still has two rows with its words at 150%. */
const NARROW = "(max-width: 53rem)";

interface Section {
  to:
    | "/"
    | "/accounts"
    | "/investments"
    | "/business"
    | "/inbox"
    | "/documents"
    | "/schedules"
    | "/budgets"
    | "/reports"
    | "/history";
  words: MessageId;
  /** How much waits there, and how that is said. */
  waiting?: { count: (book: BookView) => number; words: MessageId };
}

const SECTIONS: readonly Section[] = [
  { to: "/", words: "nav.overview" },
  { to: "/accounts", words: "nav.accounts" },
  { to: "/investments", words: "nav.investments" },
  { to: "/business", words: "nav.business" },
  {
    to: "/inbox",
    words: "nav.inbox",
    waiting: { count: (book) => book.waitingLines, words: "nav.inbox.waiting" },
  },
  {
    to: "/documents",
    words: "nav.documents",
    waiting: { count: (book) => book.documentsToReview, words: "nav.documents.toReview" },
  },
  {
    to: "/schedules",
    words: "nav.schedules",
    waiting: { count: (book) => book.dueSchedules, words: "nav.schedules.due" },
  },
  { to: "/budgets", words: "nav.budgets" },
  { to: "/reports", words: "nav.reports" },
  { to: "/history", words: "nav.history" },
];

/** Whether an address is in a section. An account's register is part of the accounts. */
function isIn(path: string, { to }: Section): boolean {
  return (
    path === to ||
    (to !== "/" && path.startsWith(`${to}/`)) ||
    (to === "/accounts" && path.startsWith("/account/"))
  );
}

export function Sections(props: { book: BookView | undefined }) {
  const t = useT();
  const navigate = useNavigate();
  const path = useRouterState({ select: (state) => state.location.pathname });
  const isNarrow = useMediaQuery(NARROW);
  // The settings are in none of them.
  const current = SECTIONS.find((section) => isIn(path, section));

  return (
    <nav className="topbar-sections" aria-label={t("nav.sections")}>
      {isNarrow ? (
        <MenuTrigger>
          <Button
            className="bar-button"
            {...(current && {
              "aria-label": t("nav.sections.at", { section: t(current.words) }),
            })}
          >
            {t(current ? current.words : "nav.sections")}
            <Icon name="chevronDown" size={18} />
          </Button>
          <Popover className="menu-popover" placement="bottom start">
            <Menu
              className="menu"
              aria-label={t("nav.sections")}
              selectionMode="single"
              selectedKeys={current ? [current.to] : []}
              onAction={(to) => void navigate({ to: to as Section["to"] })}
            >
              {SECTIONS.map((section) => (
                <MenuItem
                  key={section.to}
                  id={section.to}
                  className="menu-item"
                  textValue={t(section.words)}
                >
                  {t(section.words)}
                  <Waiting section={section} book={props.book} className="tab-count" />
                </MenuItem>
              ))}
            </Menu>
          </Popover>
        </MenuTrigger>
      ) : (
        SECTIONS.map((section) => (
          <Link
            key={section.to}
            to={section.to}
            className="topbar-section"
            activeOptions={{ exact: section.to === "/" }}
            aria-current={section === current ? "page" : undefined}
          >
            {t(section.words)}
            <Waiting section={section} book={props.book} className="topbar-count" />
          </Link>
        ))
      )}
    </nav>
  );
}

/** How much waits in a section, as a figure beside its name. */
function Waiting(props: { section: Section; book: BookView | undefined; className: string }) {
  const t = useT();
  const { waiting } = props.section;
  const count = waiting && props.book ? waiting.count(props.book) : 0;
  if (!waiting || count === 0) {
    return null;
  }
  return (
    <span className={props.className}>
      <span aria-hidden="true">{count.toLocaleString(readerLocale())}</span>
      <span className="sr-only">{t(waiting.words, { count })}</span>
    </span>
  );
}
