// Works Grev as a person does, for the trials: starts it, presses its buttons, types, reads what its
// pages say and takes their picture. It goes through the debugging port of the web view that shows
// the pages. Only a Grev that was started with one has it.

import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";

export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** Asks again and again until there is an answer, and gives it. */
export async function until(what, ask, ms = 30_000) {
  const end = Date.now() + ms;
  let why;
  do {
    why = "";
    try {
      const found = await ask();
      if (found) {
        return found;
      }
    } catch (error) {
      why = `: ${error.message}`;
    }
    await sleep(200);
  } while (Date.now() < end);
  throw new Error(`${what}: not there after ${ms / 1000} seconds${why}`);
}

/** What a program is told so that its pages can be worked through `port`. */
export const withPort = (port) => ({
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
});

/** Starts a program. `ended` tells the code it ended with, once it has. */
export function start(program, { args = [], env = {} } = {}) {
  const child = spawn(program, args, { stdio: "ignore", env: { ...process.env, ...env } });
  const ended = new Promise((done, fail) => {
    child.on("exit", done);
    child.on("error", fail);
  });
  return { pid: child.pid, ended };
}

/** Finds what is shown on a page by its selector and, if one is given, by the name it goes by. */
const FIND = `window.__find ??= (selector, name) =>
  [...document.querySelectorAll(selector)].find((each) => {
    const called = each.getAttribute("aria-label") || each.innerText || "";
    return (
      each.checkVisibility({ visibilityProperty: true }) &&
      (name === undefined || called.replace(/\\s+/g, " ").trim() === name)
    );
  }) ?? null;`;

/** The page of the Grev that answers on `port`. */
export async function connect(port, ms = 60_000) {
  const target = await until(
    "Grev's page",
    async () => {
      const pages = await fetch(`http://127.0.0.1:${port}/json`).then((answer) => answer.json());
      return pages.find((each) => each.type === "page");
    },
    ms,
  );
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => {
    socket.onopen = done;
    socket.onerror = () => fail(new Error("Grev's page does not let anyone in."));
  });
  const waiting = new Map();
  let last = 0;
  socket.onmessage = ({ data }) => {
    const { id, error, result } = JSON.parse(data);
    const [done, fail] = waiting.get(id) ?? [];
    waiting.delete(id);
    if (error) {
      fail?.(new Error(error.message));
    } else {
      done?.(result);
    }
  };
  socket.onclose = () => {
    for (const [, fail] of waiting.values()) {
      fail(new Error("Grev's page is gone."));
    }
    waiting.clear();
  };
  const send = (method, params = {}) =>
    new Promise((done, fail) => {
      last += 1;
      waiting.set(last, [done, fail]);
      socket.send(JSON.stringify({ id: last, method, params }));
    });

  const page = {
    send,
    leave: () => socket.close(),

    /** What an expression of the page's own language comes to. */
    async ask(expression) {
      const { result, exceptionDetails } = await send("Runtime.evaluate", {
        expression: `${FIND} ${expression}`,
        awaitPromise: true,
        returnByValue: true,
      });
      if (exceptionDetails) {
        throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
      }
      return result.value;
    },

    /** The words of what a selector finds, on one line. Empty if there is nothing. */
    words: (selector = "body") =>
      page.ask(
        `(document.querySelector(${JSON.stringify(selector)})?.textContent ?? "").replace(/\\s+/g, " ").trim()`,
      ),

    /** Waits until the page says `words`. */
    sees: (words, ms) =>
      until(
        `“${words}”`,
        async () =>
          page.ask(
            `document.body.innerText.replace(/\\s+/g, " ").includes(${JSON.stringify(words)})`,
          ),
        ms,
      ),

    /** Presses with the mouse what is there, can be used, and is covered by nothing. */
    async press(selector, name) {
      const found = `__find(${JSON.stringify(selector)}, ${JSON.stringify(name)})`;
      const [x, y] = await until(`${name ?? selector} to press`, () =>
        page.ask(`(() => {
          const found = ${found};
          if (!found || found.disabled || found.getAttribute("aria-disabled") === "true") return null;
          found.scrollIntoView({ block: "nearest" });
          const { x, y, width, height } = found.getBoundingClientRect();
          const middle = [x + width / 2, y + height / 2];
          return found.contains(document.elementFromPoint(...middle)) ? middle : null;
        })()`),
      );
      const mouse = (type, more) => send("Input.dispatchMouseEvent", { type, x, y, ...more });
      await mouse("mouseMoved");
      await mouse("mousePressed", { button: "left", clickCount: 1 });
      await mouse("mouseReleased", { button: "left", clickCount: 1 });
      await sleep(300);
    },

    button: (name) => page.press("button", name),

    async type(text) {
      await send("Input.insertText", { text });
      await sleep(200);
    },

    async escape() {
      const key = { key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 };
      await send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...key });
      await send("Input.dispatchKeyEvent", { type: "keyUp", ...key });
      await sleep(300);
    },

    /** Goes to one of Grev's screens, such as #/documents. */
    async go(screen) {
      await page.ask(`location.hash = ${JSON.stringify(screen)}`);
      await sleep(500);
    },

    /** Gives files to the page, as Windows' own window for choosing them does. */
    async give(files) {
      const chooser = 'document.querySelector("main input[type=file]")';
      await until("where files go", () => page.ask(`Boolean(${chooser})`));
      const { result } = await send("Runtime.evaluate", { expression: chooser });
      await send("DOM.setFileInputFiles", { objectId: result.objectId, files });
    },

    async picture(file) {
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      writeFileSync(file, Buffer.from(data, "base64"));
    },
  };
  return page;
}
