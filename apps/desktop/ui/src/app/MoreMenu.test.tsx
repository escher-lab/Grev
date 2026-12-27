// The "More" menu, and how large everything on the screen is, as a person meets them.

import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { fakeEngine } from "../test/fakeEngine";
import { RECENT } from "../test/fakePlaces";
import { App } from "./App";

async function openApp(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  render(<App engine={fake.engine} />);
  await screen.findByRole("heading", { name: "Overview", level: 1 });
  return { ...fake, user: userEvent.setup() };
}

describe("the More menu", () => {
  it("holds the settings, what Grev is, and closing the book", async () => {
    const { user } = await openApp();

    await user.click(screen.getByRole("button", { name: "More" }));
    expect((await screen.findAllByRole("menuitem")).map((item) => item.textContent)).toEqual([
      "Settings",
      "About Grev",
      "Close book",
    ]);
    await user.click(screen.getByRole("menuitem", { name: "Close book" }));

    expect(
      await screen.findByRole("heading", { name: "Open a book or start a new one" }),
    ).toBeVisible();
  });

  it("leaves no page of the book that was closed to the next one", async () => {
    const { user } = await openApp({ places: { recent: RECENT } });
    await user.click(screen.getByRole("link", { name: "Accounts" }));
    await user.click(await screen.findByRole("link", { name: "Groceries" }));
    await screen.findByRole("heading", { name: "Groceries", level: 1 });

    await user.click(screen.getByRole("button", { name: "More" }));
    await user.click(await screen.findByRole("menuitem", { name: "Close book" }));
    await user.click(await screen.findByRole("button", { name: /^Household/ }));

    expect(await screen.findByRole("heading", { name: "Overview", level: 1 })).toBeVisible();
    expect(screen.queryByRole("heading", { name: "Groceries" })).not.toBeInTheDocument();
    expect(window.location.hash).toBe("#/");
  });

  it("is worked by the keyboard, and has the focus back afterwards", async () => {
    const { user } = await openApp();
    const more = screen.getByRole("button", { name: "More" });
    more.focus();

    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    const about = await screen.findByRole("dialog", { name: "About Grev" });
    expect(within(about).getByText(/github\.com\/escher-lab\/Grev/)).toBeVisible();
    await user.keyboard("{Escape}");

    await waitFor(() => expect(more).toHaveFocus());
  });
});

describe("the text size", () => {
  const sizes = () => within(screen.getByRole("region", { name: "Text size" }));
  const chosen = () =>
    sizes()
      .getAllByRole("button")
      .filter((button) => button.getAttribute("aria-pressed") === "true")
      .map((button) => button.textContent);

  async function openSizes(options: Parameters<typeof fakeEngine>[0] = {}) {
    const opened = await openApp(options);
    await opened.user.click(screen.getByRole("button", { name: "More" }));
    await opened.user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    await waitFor(() => expect(chosen()).toEqual(["100%"]));
    return opened;
  }

  it("is chosen on the Settings page, and kept", async () => {
    const { user, backups } = await openSizes();
    expect(
      sizes()
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["100%", "110%", "125%", "150%", "175%"]);

    await user.click(sizes().getByRole("button", { name: "150%" }));

    await waitFor(() => expect(chosen()).toEqual(["150%"]));
    expect(backups.asked).toEqual([["saveTextSize", 150]]);
  });

  it("changes with Ctrl and + or − from anywhere, a text field too, and says so", async () => {
    const { user, backups } = await openApp();
    await user.click(screen.getByRole("link", { name: "Accounts" }));
    await user.click(await screen.findByRole("searchbox"));

    await user.keyboard("{Control>}+{/Control}");
    expect(await screen.findByText("Text size 110%")).toBeInTheDocument();
    // Each press goes on from the one before, whether or not that is kept yet. The last of these
    // finds nothing larger.
    await user.keyboard("{Control>}===={/Control}");
    expect(await screen.findByText("Text size 175%, the largest there is")).toBeInTheDocument();
    await user.keyboard("{Control>}-{/Control}");
    expect(await screen.findByText("Text size 150%")).toBeInTheDocument();
    await user.keyboard("{Control>}0{/Control}");
    expect(await screen.findByText("Text size 100%")).toBeInTheDocument();
    await user.keyboard("{Control>}-{/Control}");
    expect(await screen.findByText("Text size 100%, the smallest there is")).toBeInTheDocument();

    expect(screen.getByRole("searchbox")).toHaveValue("");
    await waitFor(() =>
      expect(backups.asked).toEqual(
        [110, 125, 150, 175, 150, 100].map((size) => ["saveTextSize", size]),
      ),
    );
  });

  it("leaves other keys alone, those that type with Ctrl and Alt among them", async () => {
    const { backups } = await openApp();

    // What was typed goes on to whatever has the focus.
    expect(fireEvent.keyDown(document.body, { key: "+" })).toBe(true);
    expect(fireEvent.keyDown(document.body, { key: "0", ctrlKey: true, altKey: true })).toBe(true);
    expect(fireEvent.keyDown(document.body, { key: "s", ctrlKey: true })).toBe(true);
    expect(backups.asked).toEqual([]);
  });

  it("is left to the browser where there is one", async () => {
    const { backups } = await openSizes({ backups: { enlargesPage: false } });

    expect(fireEvent.keyDown(document.body, { key: "+", ctrlKey: true })).toBe(true);
    expect(backups.asked).toEqual([]);
    expect(sizes().getByText(/^This is for the desktop app\./)).toBeVisible();
  });

  it("goes back to what it was if it cannot be kept, and says why", async () => {
    const { user, backups } = await openSizes();
    backups.refusals.saveTextSize = {
      code: "settings.not_kept",
      message: "not kept",
      details: { why: "Access is denied." },
    };

    await user.click(sizes().getByRole("button", { name: "125%" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "That could not be remembered on this computer: Access is denied.",
    );
    await waitFor(() => expect(chosen()).toEqual(["100%"]));
  });
});
