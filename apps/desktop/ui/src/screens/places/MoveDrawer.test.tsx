// Where the open book is, as a person meets it, with a stand-in for the engine: what is said of a
// place that is no good for it, and moving it to another.

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import type { PlaceView } from "../../engine";
import { fakeEngine } from "../../test/fakeEngine";
import { type PlaceOptions, SYNCED } from "../../test/fakePlaces";

async function openBook(places: PlaceOptions = {}) {
  const fake = fakeEngine({ places });
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await screen.findByRole("heading", { name: "Needs attention" });
  return { ...fake, user };
}

const attention = () => within(screen.getByRole("region", { name: "Needs attention" }));
const CLOUD = "This book is in a folder that Dropbox keeps in the cloud, where it can be damaged.";

/** A promise, and what settles it. */
function held(): { wait: Promise<void>; release: () => Promise<void> } {
  let release = () => {};
  const wait = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { wait, release: () => act(async () => release()) };
}

describe("a book in no good place", () => {
  const network: PlaceView = { folder: "\\\\server\\books", kind: "network", service: null };

  it.each<[string, PlaceView]>([
    [CLOUD, SYNCED],
    [
      "This book is in a folder that is kept in the cloud, where it can be damaged.",
      { ...SYNCED, service: null },
    ],
    ["This book is on a network, where it can be damaged.", network],
    [
      "This book is in a folder that is deleted if Grev is uninstalled.",
      { ...network, kind: "reserved" },
    ],
  ])("is spoken of on the Overview: %s", async (line, whereabouts) => {
    await openBook({ whereabouts });

    expect(await attention().findByText(line)).toBeVisible();
    expect(attention().getByRole("button", { name: "Move it" })).toHaveAccessibleDescription(line);
  });

  it("is left where it is if somebody says so, and that is remembered", async () => {
    const { user, places } = await openBook({ whereabouts: SYNCED });
    await user.click(await attention().findByRole("button", { name: "Keep it here" }));

    await waitFor(() => expect(attention().queryByText(CLOUD)).not.toBeInTheDocument());
    expect(places.asked).toEqual([["keepBookHere"]]);
    // The keyboard keeps its place.
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "Needs attention" })).toHaveFocus(),
    );
    // Settings says it still, with the way to move it.
    await user.click(screen.getByRole("button", { name: "More" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    const book = within(await screen.findByRole("region", { name: "This book" }));
    expect(await book.findByText(CLOUD)).toBeVisible();
    expect(book.getByRole("button", { name: "Move it to another folder" })).toBeVisible();
  });

  it("is not spoken of where the place is good", async () => {
    await openBook();

    expect(attention().queryByRole("button", { name: "Move it" })).not.toBeInTheDocument();
  });
});

describe("moving a book", () => {
  async function start(options: PlaceOptions = {}) {
    const opened = await openBook({ whereabouts: SYNCED, ...options });
    await opened.user.click(await attention().findByRole("button", { name: "Move it" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Move this book" }));
    return { ...opened, drawer };
  }
  const move = { name: "Move it" };

  it("takes it to the place shown, and says where it is and what became of the old folder", async () => {
    const { user, places, drawer } = await start();
    const now = within(drawer.getByRole("region", { name: "Where it is now" }));
    expect(now.getByText(SYNCED.folder)).toBeVisible();
    const where = within(drawer.getByRole("group", { name: "Where to keep it" }));
    expect(await where.findByText("C:\\Users\\Sam\\Grev")).toBeVisible();
    await user.click(where.getByRole("button", { name: "Choose another place" }));
    expect(await where.findByText("D:\\Accounts")).toBeVisible();

    await user.click(drawer.getByRole("button", move));

    const told = within(await screen.findByRole("dialog", { name: "The book has moved" }));
    expect(places.asked).toEqual([
      ["chooseBooksPlace", "Choose where to keep the book", true, "C:\\Users\\Sam\\Grev"],
      ["moveBook", "D:\\Accounts"],
    ]);
    expect(told.getByText("D:\\Accounts\\Household")).toBeVisible();
    expect(told.getByText("Its 2 documents came with it.")).toBeVisible();
    const old = within(told.getByRole("region", { name: "The old folder" }));
    expect(old.getByText(`${SYNCED.folder} (moved to D:\\Accounts)`)).toBeVisible();
    expect(old.getByText(/^It has another name now.*Nothing in it was deleted\./)).toBeVisible();

    // Nothing is left to be said of it, and the keyboard keeps its place.
    await user.click(told.getAllByRole("button", { name: "Close" }).at(-1) as HTMLElement);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(attention().queryByText(CLOUD)).not.toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "Needs attention" })).toHaveFocus(),
    );
  });

  it.each([
    ["shared", /^It holds more than the book, so it keeps its name\./],
    ["held", /^Another program has it open, so it keeps its name\./],
    ["as_it_was", /^Another program has the old book open.*do not use the book there/],
  ] as const)("says so if the old folder could not be renamed: %s", async (kind, words) => {
    const { user, drawer } = await start({
      moved: { missing: 3, damaged: 1, old: { kind, path: SYNCED.folder } },
    });
    await drawer.findByText("C:\\Users\\Sam\\Grev");
    await user.click(drawer.getByRole("button", move));

    const told = within(await screen.findByRole("dialog", { name: "The book has moved" }));
    expect(told.getByText(words)).toBeVisible();
    expect(told.getByText("2 documents came with it.")).toBeVisible();
    expect(
      told.getByText(
        /^The files of 3 documents were missing before the move\. 1 document was damaged before the move/,
      ),
    ).toBeVisible();
    // Which one it is, a check of the book says.
    await user.click(told.getByRole("link", { name: "Check the book to see which" }));
    expect(await screen.findByRole("heading", { name: "Settings", level: 1 })).toBeVisible();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("says how far it has got, and is seen through once it comes to the book itself", async () => {
    const hold = held();
    const { user, places, drawer } = await start({ holds: { moveBook: hold.wait } });
    await drawer.findByText("C:\\Users\\Sam\\Grev");
    await user.click(drawer.getByRole("button", move));
    const bar = await drawer.findByRole("progressbar", { name: "Copying its files" });
    expect(bar).not.toHaveAttribute("value");

    act(() => places.announceMoved({ done: 1024, all: 4096 }));
    expect(bar).toHaveAttribute("value", "1024");
    expect(drawer.getByText(/^1\sMB of 4\sMB$/)).toBeVisible();
    // It is over everything else until it is done.
    await user.keyboard("{Escape}");
    for (const name of ["Cancel", "Choose another place"]) {
      expect(drawer.getByRole("button", { name })).toBeDisabled();
    }
    expect(drawer.getByRole("button", { name: "Stop" })).not.toHaveAttribute("aria-disabled");

    act(() => places.announceMoved({ done: 4096, all: 4096 }));
    expect(
      drawer.getByRole("progressbar", { name: "Opening and checking it in its new place" }),
    ).not.toHaveAttribute("value");
    await user.click(drawer.getByRole("button", { name: "Stop" }));
    expect(places.asked).toEqual([["moveBook", "C:\\Users\\Sam\\Grev"]]);

    await hold.release();
    expect(await screen.findByRole("dialog", { name: "The book has moved" })).toBeVisible();
  });

  it("can be stopped, and the book is then where it was", async () => {
    const { user, places, drawer } = await start({ holds: { moveBook: new Promise(() => {}) } });
    await drawer.findByText("C:\\Users\\Sam\\Grev");
    await user.click(drawer.getByRole("button", move));
    await user.click(await drawer.findByRole("button", { name: "Stop" }));

    expect(
      await drawer.findByText("The move was stopped. The book is where it was."),
    ).toBeVisible();
    expect(places.asked.map(([call]) => call)).toEqual(["moveBook", "stopMove"]);
    // It can be left, or begun again.
    expect(drawer.getByRole("button", move)).toBeEnabled();
    await user.click(drawer.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(attention().getByText(CLOUD)).toBeVisible();
  });

  it("says why it could not be done, and that the book is where it was", async () => {
    const { user, places, drawer } = await start();
    await drawer.findByText("C:\\Users\\Sam\\Grev");
    places.refusals.moveBook = {
      code: "move.failed",
      message: "in use",
      details: { folder: "C:\\Users\\Sam\\Grev", reason: "in_use" },
    };
    await user.click(drawer.getByRole("button", move));

    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "Another program is using the book’s files, so the book is where it was. Close that program, then try again.",
    );
    expect(drawer.getByRole("button", move)).toBeEnabled();
  });

  it("has to be told where to if it is where books are kept already", async () => {
    const { user, drawer } = await start({ suggested: null });
    expect(await drawer.findByText("Choose a place for it on this computer.")).toBeVisible();
    expect(drawer.getByRole("button", move)).toBeDisabled();

    await user.click(drawer.getByRole("button", { name: "Choose a place" }));
    expect(await drawer.findByText("D:\\Accounts")).toBeVisible();
    expect(drawer.getByRole("button", move)).toBeEnabled();
  });
});
