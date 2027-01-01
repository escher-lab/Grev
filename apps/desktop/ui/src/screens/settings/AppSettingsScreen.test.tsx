// The Settings page as a person meets it, with a stand-in for the engine: the book's copies and
// their second place, going back to one, where the book is, and the settings kept elsewhere.

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { bookCopy, COPIES } from "../../test/fakeBackups";
import { fakeEngine } from "../../test/fakeEngine";

async function openSettings(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("button", { name: "More" }));
  await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
  await screen.findByRole("heading", { name: "Settings", level: 1 });
  await screen.findByText(/^The latest copy is from|^There is no copy yet/);
  return { ...fake, user };
}

const region = (name: string) => within(screen.getByRole("region", { name }));
const copies = () => region("Backups");
const place = () => region("A second place for the copies");

/** A promise, and what settles it. */
function held(): { wait: Promise<void>; release: () => Promise<void> } {
  let release = () => {};
  const wait = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { wait, release: () => act(async () => release()) };
}

describe("the book's copies", () => {
  it("are said to be there, with when the latest was made and how many there are", async () => {
    await openSettings();

    expect(
      copies().getByText(
        /^The latest copy is from Dec 24, 2026.*The book has not changed since\.$/,
      ),
    ).toBeVisible();
    expect(copies().getByText(/^3, taking 3\sMB$/)).toBeVisible();
    expect(copies().getByText("C:\\Books\\Household\\backups")).toBeVisible();
  });

  it("are made when asked for, and that is said", async () => {
    const { user, backups } = await openSettings({
      backups: { copies: [bookCopy("old", "2026-12-20T17:00:00Z")] },
    });
    expect(copies().getByText(/The book has changed since\.$/)).toBeVisible();

    await user.click(copies().getByRole("button", { name: "Make a copy now" }));

    expect(await copies().findByText("A copy is made.")).toBeVisible();
    expect(
      copies().getByText(/^The latest copy is from Dec 25, 2026.*has not changed since\.$/),
    ).toBeVisible();
    expect(backups.asked).toEqual([["makeBackup"]]);
  });

  it("say why the last one could not be made, and why the next one cannot", async () => {
    const { user, backups } = await openSettings({ backups: { copies: [], failing: "full" } });
    expect(
      copies().getByText("The last try to make a copy did not work: the disk is full."),
    ).toBeVisible();
    expect(copies().getByRole("button", { name: "Go back to an earlier copy" })).toBeDisabled();

    backups.refusals.makeBackup = {
      code: "backup.failed",
      message: "no copy",
      details: { folder: "C:\\Books\\Household\\backups", reason: "denied" },
    };
    await user.click(copies().getByRole("button", { name: "Make a copy now" }));

    expect(await copies().findByRole("alert")).toHaveTextContent(
      "No copy of the book could be made in C:\\Books\\Household\\backups: Grev is not allowed to write there.",
    );
  });

  it("hold everything after an update, though the book is kept another way since", async () => {
    const before = bookCopy("upgrade", "2026-12-24T17:00:00Z", {
      reason: "upgrade",
      olderVersion: true,
      unchangedSince: true,
    });
    await openSettings({ backups: { copies: [before] } });
    expect(
      copies().getByText(/^The latest copy is from .* The book has not changed since\.$/),
    ).toBeVisible();
    // It can still be gone back to, should the update have gone wrong.
    expect(copies().getByRole("button", { name: "Go back to an earlier copy" })).toBeEnabled();
  });

  it("are asked for again once the app has seen to them by itself", async () => {
    const { backups } = await openSettings({ backups: { copies: [] } });
    expect(copies().getByText(/^There is no copy yet/)).toBeVisible();

    act(() => backups.announceCopied(COPIES));

    expect(await copies().findByText(/^The latest copy is from Dec 24, 2026/)).toBeVisible();
  });
});

describe("a second place for the copies", () => {
  it("is chosen, and everything is brought there at once", async () => {
    const { user, backups } = await openSettings();
    expect(place().getByText(/^Anyone who can open that folder can read everything/)).toBeVisible();

    await user.click(place().getByRole("button", { name: "Choose a folder" }));

    expect(await place().findByText(/^Everything was there on Dec 25, 2026/)).toBeVisible();
    expect(place().getByText("E:\\Copies\\Household")).toBeVisible();
    expect(backups.asked).toEqual([
      ["chooseSecondPlace", "Choose a second place for the copies"],
      ["bringToSecondPlace"],
    ]);
  });

  it("says that it is being brought there for as long as that takes", async () => {
    const bringing = held();
    const { user, backups } = await openSettings({
      backups: { secondPlace: {}, holds: { bringToSecondPlace: bringing.wait } },
    });

    const bring = place().getByRole("button", { name: "Copy there now" });
    await user.click(bring);

    expect(
      await place().findByText("Copying there now. The first time can take a while."),
    ).toBeVisible();
    // Pressed again it does nothing, but it keeps the focus.
    await user.click(bring);
    expect(bring).toHaveFocus();
    expect(backups.asked).toEqual([["bringToSecondPlace"]]);
    // Another can be chosen meanwhile, or none.
    expect(place().getByRole("button", { name: "Choose another folder" })).toBeEnabled();
    expect(place().getByRole("button", { name: "Stop copying there" })).toBeEnabled();
    await bringing.release();
    expect(await place().findByText(/^Everything was there on/)).toBeVisible();
  });

  it("stays as it was when no folder is chosen", async () => {
    const { user, backups } = await openSettings({ backups: { choosesNone: true } });

    await user.click(place().getByRole("button", { name: "Choose a folder" }));

    await waitFor(() => expect(backups.asked).toHaveLength(1));
    expect(place().getByRole("button", { name: "Choose a folder" })).toBeEnabled();
    expect(place().queryByRole("button", { name: "Stop copying there" })).not.toBeInTheDocument();
  });

  it("is not a folder inside the book's own", async () => {
    const { user, backups } = await openSettings();
    backups.refusals.chooseSecondPlace = {
      code: "backup.place",
      message: "inside",
      details: { folder: "C:\\Books\\Household\\backups", reason: "inside" },
    };

    await user.click(place().getByRole("button", { name: "Choose a folder" }));

    expect(await place().findByRole("alert")).toHaveTextContent(
      "C:\\Books\\Household\\backups is inside the book’s own folder, so it would be no second place. Choose one elsewhere.",
    );
  });

  it("gets each copy made by hand too", async () => {
    const { user, backups } = await openSettings({ backups: { secondPlace: {} } });

    await user.click(copies().getByRole("button", { name: "Make a copy now" }));

    expect(await place().findByText(/^Everything was there on Dec 25, 2026/)).toBeVisible();
    expect(backups.asked).toEqual([["makeBackup"], ["bringToSecondPlace"]]);
  });

  it("says once what is in the way, and is tried again", async () => {
    const { user, backups } = await openSettings({
      backups: { secondPlace: { trouble: "missing" } },
    });
    const trouble =
      /^The last try did not work: the folder is not there, as when a disk is not connected\. Everything was there on Dec 24, 2026/;
    expect(place().getByText(trouble)).toBeVisible();

    backups.refusals.bringToSecondPlace = {
      code: "backup.place",
      message: "missing",
      details: { folder: "E:\\Copies", reason: "missing" },
    };
    await user.click(place().getByRole("button", { name: "Try again" }));
    expect(await place().findByText(trouble)).toBeVisible();
    expect(place().queryByRole("alert")).not.toBeInTheDocument();

    delete backups.refusals.bringToSecondPlace;
    await user.click(place().getByRole("button", { name: "Try again" }));
    expect(await place().findByText(/^Everything was there on Dec 25, 2026/)).toBeVisible();
    expect(place().getByRole("button", { name: "Copy there now" })).toBeVisible();
  });

  it("is left, with what it holds", async () => {
    const { user } = await openSettings({ backups: { secondPlace: {} } });

    await user.click(place().getByRole("button", { name: "Stop copying there" }));

    expect(
      await place().findByText(
        "Copies now stay in the book’s own folder. What is in E:\\Copies is left as it is.",
      ),
    ).toBeVisible();
    expect(place().getByRole("button", { name: "Choose a folder" })).toBeVisible();
  });
});

describe("going back to an earlier copy", () => {
  async function openChoice(options: Parameters<typeof fakeEngine>[0] = {}) {
    const opened = await openSettings(options);
    await opened.user.click(copies().getByRole("button", { name: "Go back to an earlier copy" }));
    const drawer = within(
      await screen.findByRole("dialog", { name: "Go back to an earlier copy" }),
    );
    return { ...opened, drawer };
  }

  it("is a choice of the copies that can be used, each with what it holds", async () => {
    const { drawer } = await openChoice({
      backups: {
        copies: [...COPIES, bookCopy("ruined", "2026-11-20T17:00:00Z", { readable: false })],
      },
    });

    const latest = drawer.getByRole("radio", { name: /^Dec 24, 2026/ });
    expect(latest).toBeDisabled();
    expect(latest).toHaveAccessibleName(/The book is the same now\.$/);
    // The latest that is not as the book is now.
    const byHand = drawer.getByRole("radio", { name: /^Dec 20, 2026/ });
    expect(byHand).toBeChecked();
    expect(byHand).toHaveAccessibleName(/Made when you asked · 2 transactions · 1\sMB$/);
    expect(drawer.getByRole("radio", { name: /^Nov 30, 2026/ })).toHaveAccessibleName(
      /Made before an update · 1 transaction · 1\sMB\s*An earlier version of Grev made it\./,
    );
    expect(drawer.getByRole("radio", { name: /^Nov 20, 2026/ })).toBeDisabled();
  });

  it("takes the book back, and says what became of the book as it was", async () => {
    const { user, drawer, backups } = await openChoice({
      backups: {
        loose: 2,
        missing: [{ title: "Boiler manual", fileName: "boiler.pdf" }],
      },
    });
    await user.click(drawer.getByRole("radio", { name: /^Nov 30, 2026/ }));
    await user.click(drawer.getByRole("button", { name: /^Go back to Nov 30, 2026/ }));

    const told = await screen.findByRole("dialog", {
      name: "The book is back to an earlier copy",
    });
    expect(backups.asked).toEqual([["goBack", "upgrade"]]);
    expect(
      within(told).getByText(/^The book is as it was on Nov 30, 2026.*, with 1 transaction\.$/),
    ).toBeVisible();
    expect(
      within(told).getByText(/^The book as it was until now is kept as the copy from Dec 25, 2026/),
    ).toBeVisible();
    expect(told).toHaveTextContent(
      "2 documents were added after that copy was made, so the book does not list them now.",
    );
    const missing = within(
      within(told).getByRole("region", { name: "A document’s file is missing" }),
    );
    expect(missing.getByText("Boiler manual")).toBeVisible();
    expect(missing.getByText("boiler.pdf")).toBeVisible();
    expect(
      missing.getByText(/^The copy names it, but its file is no longer there\./),
    ).toBeVisible();

    await user.click(
      within(told).getByRole("link", { name: "See the files no longer in the book" }),
    );
    expect(await screen.findByRole("heading", { name: "Documents", level: 1 })).toBeVisible();
    expect(window.location.hash).toBe("#/documents/keeping");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("says where the files of a damaged book went", async () => {
    const { user, drawer } = await openChoice({
      backups: { aside: "C:\\Books\\Household\\damaged 2026-12-25" },
    });
    await user.click(drawer.getByRole("button", { name: /^Go back to Dec 20, 2026/ }));

    const told = await screen.findByRole("dialog", {
      name: "The book is back to an earlier copy",
    });
    expect(told).toHaveTextContent(
      "The files of the book that did not open are kept in C:\\Books\\Household\\damaged 2026-12-25",
    );
    expect(told).not.toHaveTextContent("The book as it was until now");

    // The drawer it was chosen in has gone, so the focus goes to the button that opened that.
    await user.keyboard("{Escape}");
    await waitFor(() =>
      expect(copies().getByRole("button", { name: "Go back to an earlier copy" })).toHaveFocus(),
    );
  });

  it("cannot be left half done", async () => {
    const going = held();
    const { user, drawer, backups } = await openChoice({
      backups: { holds: { goBack: going.wait } },
    });
    const goBack = drawer.getByRole("button", { name: /^Go back to Dec 20, 2026/ });
    await user.click(goBack);

    expect(await drawer.findByText("Going back. This can take a moment.")).toBeVisible();
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Go back to an earlier copy" })).toBeVisible();
    expect(drawer.getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(drawer.getByRole("button", { name: "Close" })).toBeDisabled();
    // Pressed again it does nothing, but it keeps the focus.
    await user.click(goBack);
    expect(goBack).toHaveFocus();
    expect(backups.asked).toEqual([["goBack", "by-hand"]]);
    await going.release();
    expect(
      await screen.findByRole("dialog", { name: "The book is back to an earlier copy" }),
    ).toBeVisible();
  });

  it("says why it could not be done, and leaves the choice open", async () => {
    const { user, drawer, backups } = await openChoice();
    backups.refusals.goBack = { code: "book.in_use", message: "in use", details: {} };
    await user.click(drawer.getByRole("button", { name: /^Go back to Dec 20, 2026/ }));

    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "Another program has this book open. Close it there, then try again.",
    );
    expect(drawer.getByRole("button", { name: /^Go back to Dec 20, 2026/ })).toBeEnabled();
  });
});

describe("the rest of the page", () => {
  it("says where the book is, and how large", async () => {
    await openSettings();

    const book = region("This book");
    expect(await book.findByText("C:\\Books\\Household")).toBeVisible();
    expect(book.getByText(/^2\sMB$/)).toBeVisible();
    expect(book.getByText(/^2 files, taking 512\sKB$/)).toBeVisible();
  });

  it("leads to the settings that are kept with what they are about", async () => {
    const { user } = await openSettings();
    const others = region("Other settings");

    expect(others.getByRole("link", { name: /^Watch a folder/ })).toHaveAttribute(
      "href",
      "/#/documents/keeping",
    );
    expect(others.getByRole("link", { name: /^Business details/ })).toHaveAttribute(
      "href",
      "/#/business/settings",
    );
    await user.click(others.getByRole("button", { name: /^Prices from the internet/ }));
    expect(await screen.findByRole("dialog", { name: "Prices from the internet" })).toBeVisible();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await user.click(others.getByRole("button", { name: /^Investment settings/ }));
    expect(await screen.findByRole("dialog", { name: "Investment settings" })).toBeVisible();
  });

  it("offers no prices from the internet where none can be fetched", async () => {
    await openSettings({ fetching: false });

    const others = region("Other settings");
    expect(others.getByRole("button", { name: /^Investment settings/ })).toBeVisible();
    expect(
      others.queryByRole("button", { name: /^Prices from the internet/ }),
    ).not.toBeInTheDocument();
  });
});
