// The sections in the bar as a person meets them in a window too narrow for their names side by side,
// as one is once its words are at their largest.

import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeEngine } from "../test/fakeEngine";
import { App } from "./App";

beforeEach(() => {
  const narrow = { matches: true, addEventListener: () => {}, removeEventListener: () => {} };
  vi.stubGlobal("matchMedia", () => narrow);
});
afterEach(() => vi.unstubAllGlobals());

async function openApp() {
  render(<App engine={fakeEngine().engine} />);
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  return userEvent.setup();
}

const sections = () => within(screen.getByRole("navigation", { name: "Sections" }));

describe("the sections in a narrow window", () => {
  it("are one menu, which says which is open and how much waits in each", async () => {
    const user = await openApp();
    expect(sections().queryByRole("link")).not.toBeInTheDocument();

    await user.click(sections().getByRole("button", { name: "Sections: Overview" }));

    const items = await screen.findAllByRole("menuitemradio");
    expect(items.map((item) => item.textContent)).toEqual([
      "Overview",
      "Accounts",
      "Investments",
      "Business",
      "Inbox44 lines waiting",
      "Documents22 documents to review",
      "Schedules11 date due",
      "Budgets",
      "Reports",
      "History",
    ]);
    expect(items.filter((item) => item.getAttribute("aria-checked") === "true")).toEqual([
      items[0],
    ]);
  });

  it("are gone to with the keyboard", async () => {
    const user = await openApp();
    sections().getByRole("button").focus();

    await user.keyboard("{Enter}{ArrowDown}{Enter}");

    expect(await screen.findByRole("heading", { name: "All accounts", level: 1 })).toBeVisible();
    expect(sections().getByRole("button", { name: "Sections: Accounts" })).toBeVisible();
  });

  it("are named as such on a page that is in none of them", async () => {
    const user = await openApp();
    await user.click(screen.getByRole("button", { name: "More" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));

    await screen.findByRole("heading", { name: "Settings", level: 1 });
    expect(sections().getByRole("button", { name: "Sections" })).toBeVisible();
  });
});
