// The rows of a long list as words make them taller, in a list of their own. The test browser
// lays nothing out, so the test says how tall each row is.

import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useRef } from "react";
import { describe, expect, it } from "vitest";
import { letListsScroll, letRowsGrow } from "../test/scroll";
import { type GrowingRows, useGrowingRows } from "./useGrowingRows";

type Rows = GrowingRows<HTMLTableSectionElement>;

/** A hundred rows. Each is 44 pixels tall to begin with, and the list shows 800. */
function List(props: { minds?: (index: number) => boolean; onDraw(rows: Rows): void }) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const rows = useGrowingRows<HTMLTableSectionElement>({
    count: 100,
    scrollRef,
    kept: [],
    ...(props.minds ? { minds: props.minds } : {}),
  });
  props.onDraw(rows);
  return (
    <div ref={scrollRef} data-scroll-root="" data-testid="list">
      <table>
        {rows.virtualizer.getVirtualItems().map((item) => (
          <tbody key={item.key} ref={rows.virtualizer.measureElement} data-index={item.index}>
            <tr data-row-index={item.index} tabIndex={-1}>
              <td>{`Row ${item.index}`}</td>
            </tr>
          </tbody>
        ))}
      </table>
    </div>
  );
}

/** Draws the list, and scrolls it to its last row. */
async function openAtEnd(minds?: (index: number) => boolean) {
  let latest: Rows | null = null;
  const rows = () => {
    if (!latest) {
      throw new Error("The list is not drawn.");
    }
    return latest;
  };
  const growRow = letRowsGrow();
  letListsScroll(() => latest?.virtualizer.getTotalSize() ?? 0);
  render(
    <List
      {...(minds ? { minds } : {})}
      onDraw={(drawn) => {
        latest = drawn;
      }}
    />,
  );
  const list = screen.getByTestId("list");
  const opened = {
    rows,
    list,
    /** Makes a row so tall, as its words would. */
    grow: (index: number, height: number) =>
      growRow(screen.getByText(`Row ${index}`).closest("tbody") as HTMLElement, height),
    /** How far a row's bottom edge is from the top of what the list shows. */
    bottomOf: (index: number) =>
      (rows().virtualizer.measurementsCache[index]?.end ?? Number.NaN) - list.scrollTop,
    /** Waits until the list has come to rest. */
    settle: () => act(() => new Promise<void>((done) => setTimeout(done, 120))),
  };
  act(() => rows().show(99, "end"));
  await screen.findByText("Row 99");
  await opened.settle();
  expect(opened.bottomOf(99)).toBe(800);
  return opened;
}

describe("the rows of a long list", () => {
  it("keep the one gone to whole in sight as it and those around it grow", async () => {
    const { bottomOf, grow, settle } = await openAtEnd();
    grow(96, 100);
    grow(98, 72);
    await settle();
    expect(bottomOf(99)).toBe(800);
    grow(99, 120);
    await settle();
    expect(bottomOf(99)).toBe(800);
  });

  it("let go of it once the list is scrolled by hand", async () => {
    const { bottomOf, grow, list, settle } = await openAtEnd();
    fireEvent.wheel(list);
    grow(99, 120);
    await settle();
    expect(bottomOf(99)).toBe(876);
  });

  it("let go of it when the scroll bar is pressed, but not when a row is", async () => {
    const { bottomOf, grow, list, settle } = await openAtEnd();
    fireEvent.pointerDown(screen.getByText("Row 98"));
    grow(99, 60);
    await settle();
    expect(bottomOf(99)).toBe(800);
    fireEvent.pointerDown(list);
    grow(99, 120);
    await settle();
    expect(bottomOf(99)).toBe(860);
  });

  it("let go of it when anything else scrolls it out of sight, as a search of the page does", async () => {
    const { grow, list, settle } = await openAtEnd();
    list.scrollTop = 0;
    fireEvent.scroll(list);
    await screen.findByText("Row 3");
    grow(3, 120);
    await settle();
    expect(list.scrollTop).toBe(0);
  });

  it("keep it while it stays in sight, whatever else scrolls the list", async () => {
    const { bottomOf, grow, list, rows, settle } = await openAtEnd();
    act(() => rows().show(90));
    await settle();
    list.scrollTop -= 88;
    fireEvent.scroll(list);
    await settle();
    expect(bottomOf(90)).toBe(492);
    grow(86, 444);
    await settle();
    expect(bottomOf(90)).toBe(800);
  });

  it("leave one that minds itself where it is as it grows, but not as others do", async () => {
    const { bottomOf, grow, settle } = await openAtEnd((index) => index === 99);
    grow(99, 120);
    await settle();
    expect(bottomOf(99)).toBe(876);
    grow(98, 72);
    await settle();
    expect(bottomOf(99)).toBe(800);
  });

  it("give the focus to one gone to once it is drawn", async () => {
    const { bottomOf, rows } = await openAtEnd();
    expect(screen.queryByText("Row 10")).toBeNull();
    act(() => rows().goTo(10));
    await waitFor(() => expect(document.activeElement).toHaveTextContent("Row 10"));
    expect(rows().isGoing()).toBe(false);
    expect(bottomOf(10)).toBe(44);
  });
});
