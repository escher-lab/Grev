// The rows of a long list: only those near the screen are drawn, and screen readers are told
// how many there are in all.

import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { RowsInView } from "./RowsInView";

interface Line {
  id: string;
  name: string;
}

const LINES: Line[] = Array.from({ length: 5000 }, (_, at) => ({
  id: `line-${at}`,
  name: `Line ${at + 1}`,
}));
const keyOf = (line: Line) => line.id;

function List(props: { lines: readonly Line[] }) {
  return (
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
          <td>{line.name}</td>
        </tr>
      )}
    />
  );
}

/** The rows a screen reader is shown, the heading's included. */
function rows(): HTMLElement[] {
  return within(screen.getByRole("table", { name: "Lines" })).getAllByRole("row");
}

describe("a table drawing the rows in view", () => {
  it("draws a screenful or so, and says how many rows there are in all", () => {
    render(<List lines={LINES} />);
    expect(screen.getByRole("table", { name: "Lines" })).toHaveAttribute("aria-rowcount", "5001");
    const drawn = rows();
    expect(drawn.length).toBeGreaterThan(10);
    expect(drawn.length).toBeLessThan(60);
    expect(drawn[1]).toHaveTextContent("Line 1");
    expect(drawn[1]).toHaveAttribute("aria-rowindex", "2");
    expect(screen.queryByText("Line 5000")).toBeNull();
  });

  it("draws the rows scrolled to", async () => {
    render(<List lines={LINES} />);
    const region = screen.getByRole("table", { name: "Lines" }).parentElement as HTMLElement;
    // Each row is 44 pixels high: 2,500 of them are scrolled past.
    Object.defineProperty(region, "scrollTop", { configurable: true, value: 44 * 2500 });
    fireEvent.scroll(region);
    expect(await screen.findByText("Line 2501")).toBeInTheDocument();
    expect(screen.queryByText("Line 1")).toBeNull();
    expect(screen.getByText("Line 2501").closest("tr")).toHaveAttribute("aria-rowindex", "2502");
  });

  it("follows the list as it changes", () => {
    const { rerender } = render(<List lines={LINES} />);
    rerender(<List lines={LINES.slice(0, 3)} />);
    expect(screen.getByRole("table", { name: "Lines" })).toHaveAttribute("aria-rowcount", "4");
    expect(rows().map((row) => row.textContent)).toEqual(["Name", "Line 1", "Line 2", "Line 3"]);
  });
});
