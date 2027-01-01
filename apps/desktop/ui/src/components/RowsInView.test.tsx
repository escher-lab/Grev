// The rows of a long list: only those near the screen are drawn, and screen readers are told
// how many there are in all. A list sent a page at a time asks for the pages near the rows
// drawn, and says a row is loading while its page is on its way. Another list is shown from its
// top.

import { I18nProvider } from "@lingui/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { type ReactNode, useState } from "react";
import { describe, expect, it } from "vitest";
import { createI18n } from "../i18n";
import { letScroll } from "../test/scroll";
import { PAGE_SIZE, type Pages, RowsInView } from "./RowsInView";
import { useFocusKeeper } from "./useFocusKeeper";

interface Line {
  id: string;
  name: string;
}

const LINES: Line[] = Array.from({ length: 5000 }, (_, at) => ({
  id: `line-${at}`,
  name: `Line ${at + 1}`,
}));
const keyOf = (line: Line) => line.id;

/** What the table needs around it, as the app gives it: its words, and somewhere to keep pages. */
function Providers(props: { children: ReactNode }) {
  const [client] = useState(
    () =>
      new QueryClient({
        defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY, retry: false } },
      }),
  );
  const [i18n] = useState(createI18n);
  return (
    <I18nProvider i18n={i18n}>
      <QueryClientProvider client={client}>{props.children}</QueryClientProvider>
    </I18nProvider>
  );
}

function List(props: { lines: readonly Line[] } | { pages: Pages<Line> }) {
  const shared = {
    keyOf,
    columns: 1,
    className: "table",
    caption: "Lines",
    head: (
      <tr aria-rowindex={1}>
        <th scope="col">Name</th>
      </tr>
    ),
    row: (line: Line, index: number) => (
      <tr aria-rowindex={index + 2}>
        <td>{line.name}</td>
      </tr>
    ),
  };
  return "pages" in props ? (
    <RowsInView pages={props.pages} {...shared} />
  ) : (
    <RowsInView items={props.lines} {...shared} />
  );
}

/** The rows a screen reader is shown, the heading's included. */
function rows(): HTMLElement[] {
  return within(screen.getByRole("table", { name: "Lines" })).getAllByRole("row");
}

/** The region the rows scroll in. */
function region(): HTMLElement {
  return screen.getByRole("table", { name: "Lines" }).parentElement as HTMLElement;
}

/** Scrolls the rows so that `past` of them are above their region. */
function scrollPast(past: number) {
  letScroll(region())(past);
}

/**
 * The lines sent a page at a time, with the first page given. Each page asked for waits until
 * it is let go, and where it starts is kept.
 */
function paged(lines: readonly Line[]) {
  const asked: number[] = [];
  const waiting: (() => void)[] = [];
  const pages: Pages<Line> = {
    key: ["lines", lines.length],
    count: lines.length,
    first: lines.slice(0, PAGE_SIZE),
    page: (offset) => {
      asked.push(offset);
      return new Promise((resolve) => {
        waiting.push(() => resolve(lines.slice(offset, offset + PAGE_SIZE)));
      });
    },
  };
  /** Sends every page asked for so far. */
  const send = async () => {
    await act(async () => {
      for (const sent of waiting.splice(0)) {
        sent();
      }
    });
  };
  return { pages, asked, send };
}

describe("a table drawing the rows in view", () => {
  it("draws a screenful or so, and says how many rows there are in all", () => {
    render(<List lines={LINES} />, { wrapper: Providers });
    expect(screen.getByRole("table", { name: "Lines" })).toHaveAttribute("aria-rowcount", "5001");
    const drawn = rows();
    expect(drawn.length).toBeGreaterThan(10);
    expect(drawn.length).toBeLessThan(60);
    expect(drawn[1]).toHaveTextContent("Line 1");
    expect(drawn[1]).toHaveAttribute("aria-rowindex", "2");
    expect(screen.queryByText("Line 5000")).toBeNull();
  });

  it("draws the rows scrolled to", async () => {
    render(<List lines={LINES} />, { wrapper: Providers });
    // Each row is 44 pixels high: 2,500 of them are scrolled past.
    scrollPast(2500);
    expect(await screen.findByText("Line 2501")).toBeInTheDocument();
    expect(screen.queryByText("Line 1")).toBeNull();
    expect(screen.getByText("Line 2501").closest("tr")).toHaveAttribute("aria-rowindex", "2502");
  });

  it("follows the list as it changes", () => {
    const { rerender } = render(<List lines={LINES} />, { wrapper: Providers });
    rerender(<List lines={LINES.slice(0, 3)} />);
    expect(screen.getByRole("table", { name: "Lines" })).toHaveAttribute("aria-rowcount", "4");
    expect(rows().map((row) => row.textContent)).toEqual(["Name", "Line 1", "Line 2", "Line 3"]);
  });
});

/** A page with a list whose rows each have a button, and the app's own keeper of the keyboard's place. */
function PageOfButtons(props: { lines: readonly Line[] }) {
  useFocusKeeper();
  return (
    <>
      <h1>The page</h1>
      <RowsInView
        items={props.lines}
        keyOf={keyOf}
        columns={1}
        className="table"
        caption="Lines"
        head={
          <tr aria-rowindex={1}>
            <th scope="col">Name</th>
          </tr>
        }
        row={(line, index) => (
          <tr aria-rowindex={index + 2}>
            <td>
              <button type="button">{line.name}</button>
            </td>
          </tr>
        )}
      />
    </>
  );
}

describe("the keyboard in a table drawing the rows in view", () => {
  const focusFirst = () => act(() => screen.getByRole("button", { name: "Line 1" }).focus());

  it("is taken nowhere else as the row it is in is scrolled away", async () => {
    render(<PageOfButtons lines={LINES} />, { wrapper: Providers });
    focusFirst();
    scrollPast(2500);
    expect(await screen.findByText("Line 2501")).toBeInTheDocument();
    await act(() => new Promise<void>((done) => setTimeout(done, 100)));
    expect(document.body).toHaveFocus();
  });

  it("goes to the page's heading once its row is no longer in the list", async () => {
    const { rerender } = render(<PageOfButtons lines={LINES} />, { wrapper: Providers });
    focusFirst();
    rerender(<PageOfButtons lines={LINES.slice(1)} />);
    await waitFor(() => expect(screen.getByRole("heading", { name: "The page" })).toHaveFocus());
  });
});

describe("a table of a list sent a page at a time", () => {
  it("draws the first page as it came, and asks at once for the page after it", async () => {
    const { pages, asked, send } = paged(LINES);
    render(<List pages={pages} />, { wrapper: Providers });
    expect(screen.getByRole("table", { name: "Lines" })).toHaveAttribute("aria-rowcount", "5001");
    expect(rows()[1]).toHaveTextContent("Line 1");
    // The next page is there before the keyboard or a scroll reaches it.
    await waitFor(() => expect(asked).toEqual([PAGE_SIZE]));
    await send();
    expect(asked).toEqual([PAGE_SIZE]);
  });

  it("says a row is loading while its page is on its way, then draws it", async () => {
    const { pages, asked, send } = paged(LINES);
    render(<List pages={pages} />, { wrapper: Providers });
    await waitFor(() => expect(asked).toEqual([PAGE_SIZE]));
    await send();
    scrollPast(2500);
    // The rows scrolled to are on the thirteenth page, and those on either side are asked for.
    const loading = await screen.findAllByText("Loading");
    expect(loading.length).toBeGreaterThan(10);
    const row = loading[0]?.closest("tr");
    expect(row).toHaveAttribute("aria-busy", "true");
    expect(row).toHaveAttribute("aria-rowindex");
    await waitFor(() => expect([...asked].sort((a, b) => a - b)).toEqual([200, 2200, 2400, 2600]));
    await send();
    expect(await screen.findByText("Line 2501")).toBeInTheDocument();
    expect(screen.getByText("Line 2501").closest("tr")).toHaveAttribute("aria-rowindex", "2502");
    expect(screen.queryByText("Loading")).toBeNull();
  });

  it("asks for no page where the first holds the whole list", async () => {
    const { pages, asked } = paged(LINES.slice(0, 30));
    render(<List pages={pages} />, { wrapper: Providers });
    expect(screen.getByRole("table", { name: "Lines" })).toHaveAttribute("aria-rowcount", "31");
    scrollPast(12);
    expect(await screen.findByText("Line 30")).toBeInTheDocument();
    expect(screen.queryByText("Loading")).toBeNull();
    expect(asked).toEqual([]);
  });

  it("follows the list as it changes", async () => {
    const { pages, send } = paged(LINES);
    const { rerender } = render(<List pages={pages} />, { wrapper: Providers });
    await send();
    rerender(<List pages={paged(LINES.slice(0, 3)).pages} />);
    expect(screen.getByRole("table", { name: "Lines" })).toHaveAttribute("aria-rowcount", "4");
    expect(rows().map((row) => row.textContent)).toEqual(["Name", "Line 1", "Line 2", "Line 3"]);
  });

  it("shows another list from its top, and leaves the same one where it is", async () => {
    const { pages, send } = paged(LINES);
    const { rerender } = render(<List pages={pages} />, { wrapper: Providers });
    await send();
    scrollPast(2500);
    await screen.findAllByText("Loading");
    // Neither a page arriving nor a change to the book, which sends the same list again, moves it.
    await send();
    expect(await screen.findByText("Line 2501")).toBeInTheDocument();
    expect(region().scrollTop).toBe(44 * 2500);
    rerender(<List pages={{ ...pages, key: [...pages.key], first: [...pages.first] }} />);
    expect(region().scrollTop).toBe(44 * 2500);

    // What another search finds is another list.
    rerender(<List pages={paged(LINES.slice(1000, 2000)).pages} />);
    expect(region().scrollTop).toBe(0);
    fireEvent.scroll(region());
    expect(rows()[1]).toHaveTextContent("Line 1001");
  });
});
