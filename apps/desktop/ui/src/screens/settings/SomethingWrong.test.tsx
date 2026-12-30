// Copying the details of a fault as a person meets it, with a stand-in for the engine.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";
import { DETAILS } from "../../test/fakeUpdates";

async function openSettings() {
  const fake = fakeEngine();
  const user = userEvent.setup();
  window.location.hash = "#/settings";
  render(<App engine={fake.engine} />);
  const section = within(await screen.findByRole("region", { name: "If something goes wrong" }));
  return { ...fake, user, section };
}

describe("the details for a report", () => {
  it("are copied when asked for, and that is said", async () => {
    const { user, section, updates } = await openSettings();
    expect(section.getByText(/Grev sends it nowhere\.$/)).toBeVisible();
    expect(
      section.getByText(/github\.com\/escher-lab\/Grev\/issues .* Everyone can read/),
    ).toBeVisible();
    expect(updates.asked).toEqual([]);

    await user.click(section.getByRole("button", { name: "Copy details for a report" }));

    expect(await section.findByText("Copied.")).toBeVisible();
    expect(await navigator.clipboard.readText()).toBe(DETAILS);
    expect(updates.asked).toEqual([["reportDetails"]]);
  });

  it("can be seen first, just as they would be copied", async () => {
    const { user, section } = await openSettings();

    await user.click(section.getByText("See the details"));

    await waitFor(() => expect(section.getByText(/Windows 10\.0/).textContent).toBe(DETAILS));
  });

  it("say so if they could not be copied, and where else they are", async () => {
    const { user, section } = await openSettings();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("denied"));

    await user.click(section.getByRole("button", { name: "Copy details for a report" }));

    expect(await section.findByRole("alert")).toHaveTextContent(
      "They could not be copied. Open “See the details” below, select them, and press Ctrl+C.",
    );
    expect(section.queryByText("Copied.")).not.toBeInTheDocument();
  });
});
