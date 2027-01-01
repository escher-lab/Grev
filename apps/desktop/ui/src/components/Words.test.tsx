// Where words that hold a path may break: after each colon or slash in it, and not within a date or
// a time.

import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { WithPath } from "./Words";

/** `text` as it is shown, parted where it may break besides at its spaces. */
function parts(text: string): string[] {
  const { container } = render(<WithPath text={text} />);
  expect(container.textContent).toBe(text);
  return container.innerHTML.split("<wbr>");
}

describe("words that hold a path", () => {
  it("may break after each colon of an account's", () => {
    expect(parts("Expenses:Food:Groceries")).toEqual(["Expenses:", "Food:", "Groceries"]);
    expect(parts("Groceries")).toEqual(["Groceries"]);
  });

  it("may break after each slash of a folder's, whichever way it leans", () => {
    expect(parts("C:\\Users\\Sam\\Grev")).toEqual(["C:\\", "Users\\", "Sam\\", "Grev"]);
    expect(parts("\\\\server\\books")).toEqual(["\\\\", "server\\", "books"]);
    expect(parts("/home/sam/Grev")).toEqual(["/", "home/", "sam/", "Grev"]);
    expect(parts("C:\\2026\\Books")).toEqual(["C:\\", "2026\\", "Books"]);
  });

  it("keep a date and a time whole", () => {
    expect(parts("Copied on 12/31/2026 at 10:30")).toEqual(["Copied on 12/31/2026 at 10:30"]);
  });
});
