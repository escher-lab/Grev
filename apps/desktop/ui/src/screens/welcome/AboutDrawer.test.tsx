// "About Grev" as a person meets it: what others made that is part of Grev has its names and its
// licences there.

import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openAbout() {
  const user = userEvent.setup();
  render(<App engine={fakeEngine().engine} />);
  await user.click(await screen.findByRole("button", { name: "More" }));
  await user.click(await screen.findByRole("menuitem", { name: "About Grev" }));
  return { user, about: within(await screen.findByRole("dialog", { name: "About Grev" })) };
}

describe("About Grev", () => {
  it("names what others made, each part folded away with its licence", async () => {
    const { user, about } = await openAbout();
    const others = within(about.getByRole("region", { name: "What others made" }));

    const crates = await others.findByText("Crates");
    const parts = others.getAllByRole("group").map((part) => part as HTMLDetailsElement);
    expect(parts.length).toBeGreaterThan(5);
    expect(parts.some((part) => part.open)).toBe(false);
    await user.click(crates);

    const part = crates.closest("details") as HTMLDetailsElement;
    expect(part.open).toBe(true);
    // One of the program's own building blocks, whoever else it brings along.
    expect(within(part).getByText(/^rusqlite \d/)).toBeVisible();
    expect(within(part).getAllByRole("listitem").length).toBeGreaterThan(200);
    for (const name of ["PDFium", "Packages", "Texts", "The installer"]) {
      // A part may have a heading of the same name inside it.
      expect(others.getAllByText(name)[0]).toBeVisible();
    }
  });

  it("has the licence of Grev itself in full", async () => {
    const { about } = await openAbout();
    const licence = within(about.getByRole("region", { name: "The licence in full" }));
    expect(licence.getByText(/^GNU GENERAL PUBLIC LICENSE/)).toBeVisible();
    expect(licence.getByText(/^ *END OF TERMS AND CONDITIONS$/)).toBeVisible();
  });
});
