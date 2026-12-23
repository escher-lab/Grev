// What a page says it has just done, on a page of its own: its words go after a while and leave
// their room, so that nothing beneath them moves, and go altogether once they may no longer be so.

import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EngineProvider } from "../../app/context";
import { fakeEngine } from "../../test/fakeEngine";
import { loadStylesheets } from "../../test/styles";
import { useAnnouncement } from "./InboxFrame";

function Page(props: { of: string }) {
  const [said, say] = useAnnouncement(props.of);
  return (
    <>
      <p role="status">{said}</p>
      <button type="button" onClick={() => say("Saved the draft.")}>
        Save
      </button>
    </>
  );
}

function openPage() {
  loadStylesheets();
  const fake = fakeEngine();
  const page = (of: string) => (
    <EngineProvider engine={fake.engine}>
      <Page of={of} />
    </EngineProvider>
  );
  const { rerender } = render(page("one"));
  const save = () => fireEvent.click(screen.getByRole("button", { name: "Save" }));
  const wait = (time: number) => act(() => vi.advanceTimersByTime(time));
  return { ...fake, save, wait, moveTo: (of: string) => rerender(page(of)) };
}

describe("what a page has just said", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("goes after ten seconds, and leaves its room so that nothing beneath it moves", () => {
    const { save, wait } = openPage();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    save();
    wait(9_900);
    expect(screen.getByText("Saved the draft.")).toBeVisible();
    wait(200);
    expect(screen.getByText("Saved the draft.")).not.toBeVisible();

    // Said again, it is news again, for as long.
    save();
    expect(screen.getByText("Saved the draft.")).toBeVisible();
    wait(9_900);
    expect(screen.getByText("Saved the draft.")).toBeVisible();
    wait(200);
    expect(screen.getByText("Saved the draft.")).not.toBeVisible();
  });

  it("goes altogether when the page moves on to something else", () => {
    const { save, moveTo } = openPage();
    save();
    moveTo("another");
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    moveTo("one");
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });
});
