// New versions of Grev as a person meets them, with a stand-in for the engine: the question whether
// Grev may look for them, a version that came out, and installing it.

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";
import { NEWER, type UpdateOptions } from "../../test/fakeUpdates";

const QUESTION = "May Grev look for new versions?";
const OUT = "Version 0.2.0 of Grev is out.";
const SEE = "See what changed";

/** A promise that never settles, for work that goes on until it is stopped. */
const never = new Promise<void>(() => {});

async function openBook(updates?: UpdateOptions, page = "") {
  const fake = fakeEngine(updates ? { updates } : {});
  const user = userEvent.setup();
  window.location.hash = page;
  render(<App engine={fake.engine} />);
  await screen.findByRole("heading", { level: 1 });
  return { ...fake, user };
}

const button = (name: string) => screen.getByRole("button", { name });
const question = () => screen.findByRole("region", { name: QUESTION });

describe("the question whether Grev may look for new versions", () => {
  it("comes once a book is open, says what GitHub sees, and waits for an answer", async () => {
    const { user, updates } = await openBook({ known: {} });

    expect(await question()).toHaveTextContent(
      /Once a day it would read one small file on GitHub\. GitHub then sees this computer’s internet address/,
    );
    // Nobody is taken away from what they are doing.
    expect(document.body).toHaveFocus();
    await user.click(screen.getByRole("link", { name: "Accounts" }));
    await screen.findByRole("heading", { name: "All accounts", level: 1 });
    expect(await question()).toBeVisible();
    expect(updates.asked).toEqual([]);
  });

  it.each([
    ["Yes, once a day", true],
    ["No", false],
  ])("is answered by “%s”, and not asked again", async (answer, allowed) => {
    const { user, updates } = await openBook({ known: {} });
    const asking = within(await question());

    await user.click(asking.getByRole("button", { name: answer }));

    await waitFor(() => expect(screen.queryByText(QUESTION)).not.toBeInTheDocument());
    expect(updates.asked).toEqual([["allowUpdates", allowed]]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("stays if the answer could not be kept, and that is said", async () => {
    const { user, updates } = await openBook({ known: {} });
    updates.refusals.allowUpdates = {
      code: "settings.not_kept",
      message: "not kept",
      details: { why: "Access is denied." },
    };
    await user.click(within(await question()).getByRole("button", { name: "No" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "That could not be remembered on this computer: Access is denied.",
    );
    expect(await question()).toBeVisible();
  });

  it("does not come where there are no versions to look for, or before a book is open", async () => {
    await openBook();
    expect(screen.queryByText(QUESTION)).not.toBeInTheDocument();
  });

  it("does not come before a book is open", async () => {
    const { user } = await openBook({ known: {} });
    await question();
    await user.click(button("More"));
    await user.click(await screen.findByRole("menuitem", { name: "Close book" }));

    await screen.findByRole("heading", { name: "Open a book or start a new one" });
    expect(screen.queryByText(QUESTION)).not.toBeInTheDocument();
  });
});

describe("a version that came out", () => {
  const known = { allowed: true, offer: NEWER };

  it("is offered once Grev has found it, on every page and with no book open", async () => {
    const { user, updates } = await openBook({ known: { allowed: true } });
    expect(screen.queryByText(OUT)).not.toBeInTheDocument();

    act(() => updates.announceFound(NEWER));

    expect((await screen.findByText(OUT)).closest('[role="status"]')).not.toBeNull();
    await user.click(button("More"));
    await user.click(await screen.findByRole("menuitem", { name: "Close book" }));
    await screen.findByRole("heading", { name: "Open a book or start a new one" });
    expect(await screen.findByText(OUT)).toBeVisible();
  });

  it("is not spoken of again on a day when somebody says so", async () => {
    const { user, updates } = await openBook({ known });
    await screen.findByText(OUT);

    await user.click(button("Not today"));

    await waitFor(() => expect(screen.queryByText(OUT)).not.toBeInTheDocument());
    expect(updates.asked).toEqual([["putOffUpdate"]]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("is not offered by itself to somebody who said no", async () => {
    await openBook({ known: { allowed: false, offer: NEWER } });
    expect(screen.queryByText(OUT)).not.toBeInTheDocument();
  });

  it("says what changed and how it is installed, before anything is fetched", async () => {
    const { user, updates } = await openBook({ known });
    await screen.findByText(OUT);
    await user.click(button(SEE));

    const drawer = within(await screen.findByRole("dialog", { name: "Grev 0.2.0" }));
    expect(drawer.getByText("It came out on 01/15/2027. You have version 0.1.0.")).toBeVisible();
    const changed = within(drawer.getByRole("region", { name: "What changed" }));
    expect(changed.getAllByRole("listitem").map((point) => point.textContent)).toEqual([
      "Invoices can be sent by email.",
      "Reports open twice as fast.",
    ]);
    // It can be long, and is read before anything is pressed: so it can be scrolled by keyboard alone.
    await user.tab();
    await user.tab();
    expect(drawer.getByRole("region", { name: "What changed" })).toHaveFocus();
    const how = drawer.getByRole("region", { name: "How it is installed" });
    expect(how).toHaveTextContent(/sees this computer’s internet address again/);
    expect(how).toHaveTextContent(/What you have typed but not saved is lost/);
    expect(updates.asked).toEqual([]);

    await user.click(drawer.getAllByRole("button", { name: "Close" })[1] as HTMLElement);
    await waitFor(() => expect(button(SEE)).toHaveFocus());
  });

  async function install(options: UpdateOptions = {}) {
    const opened = await openBook({ known, ...options });
    await screen.findByText(OUT);
    await opened.user.click(button(SEE));
    const drawer = within(await screen.findByRole("dialog", { name: "Grev 0.2.0" }));
    await opened.user.click(drawer.getByRole("button", { name: "Install" }));
    return { ...opened, drawer };
  }

  it("is fetched with the drawer open over everything else, until Grev closes", async () => {
    const { user, updates, drawer } = await install();
    expect(
      await drawer.findByRole("progressbar", { name: "Fetching it from GitHub" }),
    ).not.toHaveAttribute("value");
    act(() => updates.announceFetched({ done: 16 * 1024, all: 64 * 1024 }));
    expect(drawer.getByRole("progressbar")).toHaveAttribute("value", String(16 * 1024));
    expect(drawer.getByText(/^16\sMB of 64\sMB$/)).toBeVisible();
    await user.keyboard("{Escape}");
    for (const close of drawer.getAllByRole("button", { name: "Close" })) {
      expect(close).toBeDisabled();
    }

    act(() => updates.announceFetched({ done: 64 * 1024, all: 64 * 1024 }));

    expect(
      drawer.getByRole("progressbar", {
        name: "Checking it. Grev then closes, and opens again by itself.",
      }),
    ).toBeVisible();
    expect(drawer.getByRole("button", { name: "Stop" })).toHaveAttribute("aria-disabled", "true");
    expect(updates.asked).toEqual([["installUpdate"]]);
  });

  it("can be stopped as it is fetched, which is no failure", async () => {
    const { user, updates, drawer } = await install({ holds: { installUpdate: never } });

    await user.click(await drawer.findByRole("button", { name: "Stop" }));

    expect(await drawer.findByText("That was stopped, and nothing was changed.")).toBeVisible();
    expect(updates.asked).toEqual([["installUpdate"], ["stopUpdate"]]);
    expect(drawer.queryByRole("alert")).not.toBeInTheDocument();
    // The same button starts it again.
    expect(drawer.getByRole("button", { name: "Install" })).toHaveFocus();
  });

  it("is not installed if it is not what it says it is, and the book is still open", async () => {
    let refuse = () => {};
    const { updates, drawer } = await install({
      holds: { installUpdate: new Promise((resolve) => (refuse = resolve)) },
    });
    updates.refusals.installUpdate = { code: "update.refused", message: "no", details: {} };
    await act(async () => refuse());

    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "What came from GitHub is not signed by the makers of Grev. It was not installed, and nothing was changed.",
    );
    expect(drawer.getByRole("button", { name: "Install" })).toBeEnabled();
  });
});

describe("new versions in the settings", () => {
  const section = () => screen.findByRole("region", { name: "New versions" });

  it("say all there is to say there, and nothing across the top of the page", async () => {
    const { user, updates } = await openBook({ known: {}, finds: NEWER }, "#/settings");
    const versions = within(await section());
    expect(versions.getByText("You have version 0.1.0.")).toBeVisible();
    expect(screen.queryByText(QUESTION)).not.toBeInTheDocument();

    await user.click(versions.getByRole("checkbox", { name: "Look for new versions once a day" }));
    await waitFor(() => expect(versions.getByRole("checkbox")).toBeChecked());
    act(() => updates.announceFound(NEWER));

    expect(
      await versions.findByText("You have version 0.1.0, and version 0.2.0 is out."),
    ).toBeVisible();
    expect(screen.queryByText(OUT)).not.toBeInTheDocument();
    await user.click(versions.getByRole("button", { name: SEE }));
    expect(await screen.findByRole("dialog", { name: "Grev 0.2.0" })).toBeVisible();
    expect(updates.asked).toEqual([["allowUpdates", true]]);
  });

  it("can be looked for at once, without a yes for every day", async () => {
    const { user, updates } = await openBook({ known: { allowed: false } }, "#/settings");
    const versions = within(await section());

    await user.click(versions.getByRole("button", { name: "Look now" }));

    expect(
      await versions.findByText(
        /^You have version 0\.1\.0\. Grev last looked for a newer one on Dec 29, 2026.*, and there was none\.$/,
      ),
    ).toBeVisible();
    expect(versions.getByRole("checkbox")).not.toBeChecked();
    expect(updates.asked).toEqual([["lookForUpdate"]]);
  });

  it("say why nothing could be looked for", async () => {
    const { user, updates } = await openBook({ known: {} }, "#/settings");
    const versions = within(await section());
    const refused = (reason: string) => {
      updates.refusals.lookForUpdate = {
        code: "update.unreachable",
        message: "unreachable",
        details: { reason },
      };
      return user.click(versions.getByRole("button", { name: "Look now" }));
    };

    await refused("offline");
    expect(await versions.findByRole("alert")).toHaveTextContent(
      "GitHub could not be reached. Check that this computer is online, then try again.",
    );
    await refused("missing");
    await waitFor(() =>
      expect(versions.getByRole("alert")).toHaveTextContent(
        "GitHub answered, but what Grev looked for is not there. Try again another day.",
      ),
    );
  });

  it("are not spoken of where there are none to look for", async () => {
    await openBook(undefined, "#/settings");
    await screen.findByRole("region", { name: "If something goes wrong" });
    expect(screen.queryByRole("region", { name: "New versions" })).not.toBeInTheDocument();
  });

  it("are under “About Grev” too, which is there without a book", async () => {
    const { user } = await openBook({ known: {}, finds: NEWER });
    await question();
    await user.click(button("More"));
    await user.click(await screen.findByRole("menuitem", { name: "Close book" }));
    await user.click(await screen.findByRole("button", { name: "About Grev" }));
    const about = within(await screen.findByRole("dialog", { name: "About Grev" }));

    await user.click(about.getByRole("button", { name: "Look now" }));
    await user.click(await about.findByRole("button", { name: SEE }));

    expect(await screen.findByRole("dialog", { name: "Grev 0.2.0" })).toBeVisible();
  });
});
