// Measures the register in the running desktop app, over the DevTools protocol: opening
// it, a steady scroll, a fast fling, a jump to the middle, and typing in the new line.
//
// On Windows:
//   1. grev sample <dir>                      a book of 100,000 transactions
//   2. pnpm --filter @grev/desktop installer  the app itself is target/desktop/release/Grev.exe
//   3. Start the app with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222
//      and open the sample book in it. Keep its window in view: a hidden window draws
//      less often, and the figures would be wrong.
//   4. node tools/perf/measure-register.mjs [port]
//
// It prints JSON. Frame times come from requestAnimationFrame: 60 frames a second is a
// frame every 16.7 ms.

const port = process.argv[2] ?? "9222";

const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = targets.find((target) => target.type === "page");
if (!page) {
  throw new Error(`No page to measure among ${targets.length} targets.`);
}

const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.addEventListener("open", resolve, { once: true });
  socket.addEventListener("error", reject, { once: true });
});
let nextId = 0;
const waiting = new Map();
socket.addEventListener("message", (event) => {
  const message = JSON.parse(String(event.data));
  const pending = message.id === undefined ? undefined : waiting.get(message.id);
  if (pending) {
    waiting.delete(message.id);
    if (message.error) {
      pending.reject(new Error(JSON.stringify(message.error)));
    } else {
      pending.resolve(message.result);
    }
  }
});

function send(method, params = {}) {
  const id = ++nextId;
  socket.send(JSON.stringify({ id, method, params }));
  return new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
}

async function run(expression) {
  const result = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (result.exceptionDetails) {
    throw new Error(JSON.stringify(result.exceptionDetails));
  }
  return result.result.value;
}

async function press(key) {
  // Only a key that types a character carries text. WebView2 refuses "Escape" as text.
  const typed = key.length === 1 ? { text: key, unmodifiedText: key } : {};
  await send("Input.dispatchKeyEvent", { type: "keyDown", key, ...typed });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key });
}

const report = { url: page.url };

// Open the Checking register from the chart of accounts, and wait for its rows.
report.open = await run(`(async () => {
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  location.hash = "#/accounts";
  for (let i = 0; i < 200 && !document.querySelector("a.account-name"); i++) await wait(25);
  const link = [...document.querySelectorAll("a.account-name")].find((a) => a.textContent === "Checking");
  if (!link) return { error: "There is no Checking account to open." };
  const started = performance.now();
  link.click();
  for (let i = 0; i < 400; i++) {
    if (document.querySelectorAll(".register-row:not([aria-busy])").length > 5) break;
    await wait(10);
  }
  return {
    msToRows: Math.round(performance.now() - started),
    gridRows: Number(document.querySelector("[role=grid]")?.getAttribute("aria-rowcount")),
  };
})()`);

// Scrolls upward by a number of pixels every frame, recording how long each frame took
// and how many frames showed rows still waiting for their data.
async function scroll(pixelsPerFrame, frames) {
  return run(`(async () => {
    const scroller = document.querySelector("[data-scroll-root]");
    const long = [];
    const observer = new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) long.push(Math.round(entry.duration));
    });
    try { observer.observe({ type: "longtask" }); } catch {}
    const times = [];
    let waitingFrames = 0;
    let last = performance.now();
    await new Promise((resolve) => {
      let frame = 0;
      const step = (now) => {
        times.push(now - last);
        last = now;
        if (scroller.querySelector(".register-row[aria-busy]")) waitingFrames++;
        scroller.scrollTop -= ${pixelsPerFrame};
        if (++frame < ${frames}) requestAnimationFrame(step); else resolve();
      };
      requestAnimationFrame(step);
    });
    observer.disconnect();
    times.shift();
    const sorted = [...times].sort((a, b) => a - b);
    const total = times.reduce((sum, t) => sum + t, 0);
    const at = (p) => Math.round(sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))] * 10) / 10;
    return {
      frames: times.length,
      fps: Math.round((times.length / total) * 10000) / 10,
      p50: at(0.5),
      p99: at(0.99),
      worst: at(1),
      slowerThan17ms: times.filter((t) => t > 17.5).length,
      framesWaitingForRows: waitingFrames,
      longTasks: long,
    };
  })()`);
}

// A row a frame, and then a fling of about 27 rows a frame.
report.steadyScroll = await scroll(44, 180);
report.flingScroll = await scroll(1200, 180);

// A jump to the middle, as dragging the scroll bar makes.
report.jump = await run(`(async () => {
  const scroller = document.querySelector("[data-scroll-root]");
  const started = performance.now();
  scroller.scrollTop = scroller.scrollHeight / 2;
  const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve()));
  let frames = 0;
  while (frames < 300) {
    await frame();
    frames++;
    const drawn = scroller.querySelectorAll(".register-row").length;
    if (drawn > 5 && !scroller.querySelector(".register-row[aria-busy]")) break;
  }
  return { msUntilFilled: Math.round(performance.now() - started), frames };
})()`);

// Typing in the new line's description: from each key going down to the frame after the
// one that shows it.
await run(`(async () => {
  [...document.querySelectorAll("button")].find((b) => b.textContent.includes("New transaction"))?.click();
  await new Promise((resolve) => setTimeout(resolve, 300));
  const field = document.querySelector('[role=combobox][aria-label="Description"]');
  field.focus();
  window.__latencies = [];
  field.addEventListener("keydown", () => {
    const down = performance.now();
    requestAnimationFrame(() => requestAnimationFrame(() => window.__latencies.push(performance.now() - down)));
  });
})()`);
for (const key of "Weekly shop") {
  await press(key);
  await new Promise((resolve) => setTimeout(resolve, 120));
}
await new Promise((resolve) => setTimeout(resolve, 500));
report.typing = await run(`(() => {
  const sorted = [...window.__latencies].sort((a, b) => a - b);
  return {
    keys: sorted.length,
    medianMs: Math.round(sorted[Math.floor(sorted.length / 2)] * 10) / 10,
    worstMs: Math.round(sorted[sorted.length - 1] * 10) / 10,
    suggestions: document.querySelectorAll("[role=option]").length,
  };
})()`);
// Escape closes the suggestions, and again empties the line.
await press("Escape");
await press("Escape");

console.log(JSON.stringify(report, null, 2));
socket.close();
