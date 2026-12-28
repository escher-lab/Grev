// Taking everything out of a book as a person meets it, with a stand-in for the engine.

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";
import { EXPORT_PLACE, type ExportOptions } from "../../test/fakeExport";

const FOLDER = `${EXPORT_PLACE}\\Household export 2026-12-27`;

async function openSettings(taking: ExportOptions = {}) {
  const fake = fakeEngine({ taking });
  const user = userEvent.setup();
  window.location.hash = "#/settings";
  render(<App engine={fake.engine} />);
  await screen.findByRole("heading", { name: "Settings", level: 1 });
  return { ...fake, user };
}

const section = () => within(screen.getByRole("region", { name: "Take everything out" }));
const start = () => section().getByRole("button", { name: "Choose a folder and start" });

async function goTo(user: ReturnType<typeof userEvent.setup>, page: string) {
  await user.click(screen.getByRole("button", { name: "More" }));
  await user.click(await screen.findByRole("menuitem", { name: page }));
}

/** A promise that never settles, for work that goes on until it is stopped. */
const never = new Promise<void>(() => {});

describe("taking everything out", () => {
  it("asks for a folder, and says what is in the new one and where that is", async () => {
    const { user, taking } = await openSettings();
    expect(
      section().getByText(/Anyone who can open the new folder can read everything in it\.$/),
    ).toBeVisible();

    await user.click(start());

    expect(
      await section().findByText(
        /^Everything in the book, as it was on Dec 27, 2026.*, is now in a new folder too: 1,234 transactions and 2 documents\. The note called “Read me” there says what each file holds\.$/,
      ),
    ).toBeVisible();
    expect(section().getByText(FOLDER)).toBeVisible();
    expect(section().getByRole("status")).toHaveTextContent(FOLDER);

    await user.click(section().getByRole("button", { name: "Show the folder" }));
    expect(taking.asked).toEqual([
      ["chooseExportPlace", "Choose where the new folder goes"],
      ["takeOut", EXPORT_PLACE],
      ["showExport", FOLDER],
    ]);
  });

  it("is done anew each time it is asked for", async () => {
    const { user, taking } = await openSettings();
    await user.click(start());
    await section().findByText(FOLDER);
    await user.click(start());
    await waitFor(() => expect(taking.asked).toHaveLength(4));
    expect(await section().findByText(FOLDER)).toBeVisible();
  });

  it("does nothing where no folder is chosen", async () => {
    const { user, taking } = await openSettings({ choosesNone: true });

    await user.click(start());

    await waitFor(() => expect(taking.asked).toHaveLength(1));
    expect(section().getByRole("status")).toBeEmptyDOMElement();
    expect(section().queryByRole("button", { name: "Stop" })).not.toBeInTheDocument();
    expect(start()).not.toHaveAttribute("aria-disabled");
  });

  it("goes on while other pages are open, and says how far it has got", async () => {
    let finish = () => {};
    const { user, taking } = await openSettings({
      holds: {
        takeOut: new Promise((resolve) => {
          finish = resolve;
        }),
      },
    });
    await user.click(start());
    expect(
      await section().findByRole("progressbar", { name: "Taking everything out" }),
    ).not.toHaveAttribute("value");
    // Pressed again it does nothing, but it keeps the focus.
    await user.click(start());
    expect(start()).toHaveFocus();

    await user.click(screen.getByRole("link", { name: "Accounts" }));
    await screen.findByRole("heading", { name: "All accounts", level: 1 });
    await goTo(user, "Settings");
    await screen.findByRole("heading", { name: "Settings", level: 1 });
    act(() => taking.announceTaken({ done: 1999, all: 2000 }));

    const bar = section().getByRole("progressbar", { name: "Taking everything out" });
    expect(bar).toHaveAttribute("value", "1999");
    expect(section().getByText("99%")).toBeVisible();
    act(() => section().getByRole("button", { name: "Stop" }).focus());
    await act(async () => finish());
    expect(await section().findByText(FOLDER)).toBeVisible();
    expect(start()).toHaveFocus();
    expect(taking.asked).toHaveLength(2);
  });

  it("is stopped when asked to be, which is no failure", async () => {
    const { user, taking } = await openSettings({ holds: { takeOut: never } });
    await user.click(start());
    await user.click(await section().findByRole("button", { name: "Stop" }));

    expect(
      await section().findByText("That was stopped, and nothing of it was left behind."),
    ).toBeVisible();
    expect(taking.asked.at(-1)).toEqual(["stopExport"]);
    expect(section().queryByRole("alert")).not.toBeInTheDocument();
    expect(section().queryByRole("button", { name: "Show the folder" })).not.toBeInTheDocument();
    // The button that was pressed has gone, and the focus is on the one beside it.
    expect(start()).toHaveFocus();
  });

  it("says that it is stopping for as long as that takes", async () => {
    const { user, taking } = await openSettings({ holds: { takeOut: never, stopExport: never } });
    await user.click(start());
    const stop = await section().findByRole("button", { name: "Stop" });
    await user.click(stop);
    expect(await section().findByRole("progressbar", { name: "Stopping" })).toBeVisible();
    await user.click(stop);
    expect(stop).toHaveFocus();
    expect(taking.asked.filter(([call]) => call === "stopExport")).toHaveLength(1);
  });

  it("says why it could not be done, and no longer shows what was taken out before", async () => {
    const { user, taking } = await openSettings();
    await user.click(start());
    await section().findByText(FOLDER);
    taking.refusals.takeOut = {
      code: "export.failed",
      message: "full",
      details: { folder: EXPORT_PLACE, reason: "full" },
    };
    await user.click(start());

    expect(await section().findByRole("alert")).toHaveTextContent(
      "There is not enough room in D:\\Accounts, so nothing was taken out.",
    );
    expect(section().queryByText(FOLDER)).not.toBeInTheDocument();
  });

  it("says why the new folder could not be shown", async () => {
    const { user, taking } = await openSettings();
    await user.click(start());
    await section().findByText(FOLDER);
    taking.refusals.showExport = { code: "shell.show", message: "gone", details: {} };
    await user.click(section().getByRole("button", { name: "Show the folder" }));

    expect(await section().findByRole("alert")).toHaveTextContent(
      "The folder could not be shown. It may have been moved or deleted since.",
    );
  });

  it("says which documents are not as they should be", async () => {
    const { user } = await openSettings({ taken: { missing: 1, damaged: 3 } });
    await user.click(start());
    expect(
      await section().findByText(
        "1 document has no file in the book’s own folder, so it is not in the new one. 3 documents are no longer what they were when they were added, and are in the new folder as they were found. The note names them.",
      ),
    ).toBeVisible();
  });

  it("is forgotten once the book is closed", async () => {
    const { user } = await openSettings();
    await user.click(start());
    await section().findByText(FOLDER);

    await goTo(user, "Close book");
    await screen.findByRole("button", { name: "Open a book" });
    await user.click(screen.getByRole("button", { name: "Open a book" }));
    await user.click(await screen.findByRole("button", { name: "More" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    await screen.findByRole("heading", { name: "Settings", level: 1 });

    expect(section().getByRole("status")).toBeEmptyDOMElement();
  });
});
