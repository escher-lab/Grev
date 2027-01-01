// What comes of each question that the app asks, answered by keyboard. After no, nothing has changed.
// After yes, the page goes on, and does not ask the engine for what is gone. After either, the keyboard
// has a place to go on from.

import { drawers } from "./stops/drawers";
import { states } from "./stops/states";
import { At, type Stop } from "./stops/stop";
import { Keys } from "./support/keys";
import { expect, test } from "./support/test";

/** Whether a stop shows a question, which is named with its title, as `everyDrawer` does. */
const asks = (stop: Stop) => stop.shows?.some((name) => name.includes(": ")) ?? false;

for (const stop of [...drawers, ...states].filter(asks)) {
  for (const answer of ["no", "yes"]) {
    test(`${stop.name}: ${answer}`, async ({ app, desk, made, page }) => {
      app.mayRefuse = stop.mayRefuse ?? [];
      const served = await desk.own(stop.book ?? "Studio", stop.start);
      await stop.go(new At(app, served, made));
      const lastChange = async () => {
        const { entries } = await served.ask({ type: "history", limit: 1 });
        return entries[0]?.changeSet.id;
      };
      const before = await lastChange();

      const keys = new Keys(app);
      const question = page.getByRole("alertdialog");
      // No has the focus from the start, so that a stray Enter changes nothing.
      await expect(question.getByRole("button").last()).toBeFocused();
      if (answer === "yes") {
        await keys.press("Shift+Tab");
        await expect(question.getByRole("button").first()).toBeFocused();
      }
      await keys.press("Enter");

      await expect(question).toHaveCount(0);
      await expect(page.getByRole("alert")).toHaveCount(0);
      expect(await app.route()).toBe(answer === "yes" ? (stop.after ?? stop.page) : stop.page);
      if (answer === "no") {
        expect(await lastChange()).toBe(before);
      } else if (stop.after !== undefined && stop.name.startsWith("Before deleting")) {
        // Its page went with it, so the one it leads to says what was done.
        await expect(page.getByRole("status").filter({ hasText: /^Deleted / })).toBeVisible();
      }
      expect(keys.wrong).toEqual([]);
      expect(app.wrong).toEqual([]);
    });
  }
}
