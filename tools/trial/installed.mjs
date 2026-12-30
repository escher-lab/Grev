// The trial of the installer: what a person does with Grev from the day it is installed to the day
// it is removed. ci.yml has it done on one of GitHub's computers, which has never seen Grev and is
// thrown away afterwards, by somebody who is no administrator: person.ps1 makes that person. It runs
// nowhere else, as it clears Grev's settings.
//
//   powershell -File tools/trial/person.ps1 <folder>
//
// The folder holds the installer that is tried, and what older.mjs made: an older version, which is
// installed first, and a right and a wrong signature for the update from it. Pictures go to
// `pictures` in there. What was seen is said in a notice on the run's page too, for everybody.

import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  createReadStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import { homedir, tmpdir, userInfo } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { listOf, news, workspaceVersion } from "../release/release.mjs";
import { connect, sleep, start, until, withPort } from "./app.mjs";
import { OLDER, PORT } from "./older.mjs";

const here = dirname(fileURLToPath(import.meta.url));
/** Where Grev's pages are worked through. */
const PAGES = 9333;
const APP = "io.github.escher-lab.grev";
/** Who goes through all of it, as person.ps1 names them. */
const PERSON = "Sam Quill";
const BOOK = "Household";

// ---------------------------------------------------------------------------------------
// What was seen
// ---------------------------------------------------------------------------------------

const seen = [];
const wrong = [];

export function saw(what) {
  seen.push(what);
  console.log(what);
}

/** Goes on only if this is so. */
export function sure(isSo, what) {
  if (!isSo) {
    throw new Error(`This is not so: ${what}`);
  }
  saw(what);
}

/**
 * Goes on in any case, so that one run shows all that is wrong. The trial fails at its end then.
 * `found` is what there was instead, if that helps to see why.
 */
export function check(isSo, what, found) {
  if (!isSo) {
    wrong.push(what);
  }
  saw(isSo ? what : `NOT SO: ${what}${found === undefined ? "" : ` There was: ${found}.`}`);
}

const inTime = (ended, ms) => Promise.race([ended, sleep(ms).then(() => "no end")]);
/** Which code a program ended with, Windows tells only whoever started it. */
const UNKNOWN = "an end, with a code that is not known";

const hashOf = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");

/** Every file in a folder, with the hash of what is in it. */
function filesIn(folder) {
  return readdirSync(folder, { recursive: true })
    .filter((name) => statSync(join(folder, name)).isFile())
    .sort()
    .map((name) => `${name} ${hashOf(join(folder, name))}`)
    .join("\n");
}

const powershell = (...args) =>
  execFileSync("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", ...args], {
    encoding: "utf8",
  }).trim();

/** Works a window that is not made of Grev's own pages: see window.ps1. */
export const atWindow = (what, more = {}) =>
  powershell(
    ...["-File", join(here, "window.ps1"), "-Do", what],
    ...Object.entries(more).flatMap(([name, value]) => [`-${name}`, String(value)]),
  );

/** Waits until a window says `words`, and gives all that it says. */
export const says = (title, words, ms = 60_000) =>
  until(
    `“${words}” in the window “${title}”`,
    () => {
      const said = atWindow("read", { Title: title, Seconds: 5 });
      return said.includes(words) && said;
    },
    ms,
  );

/** Which version a program says it is. */
export const versionOf = (program) =>
  powershell("-Command", `(Get-Item -LiteralPath '${program}').VersionInfo.ProductVersion`);

/** The Grev whose window is open, among those that only read documents. */
const windowOf = (program) =>
  powershell(
    "-Command",
    `Get-CimInstance Win32_Process -Filter "Name='Grev.exe'" |
      Where-Object { $_.ExecutablePath -eq '${program}' -and $_.CommandLine -notmatch 'read-documents' } |
      Select-Object -First 1 -ExpandProperty ProcessId`,
  );

const isThere = (pid) => {
  try {
    return process.kill(pid, 0);
  } catch {
    return false;
  }
};

// ---------------------------------------------------------------------------------------
// Grev
// ---------------------------------------------------------------------------------------

/** One Grev: where its program, its settings and its pictures are, and what it is started with. */
export class Grev {
  constructor({ program, settings, pictures, env = {} }) {
    Object.assign(this, { program, settings, pictures, env });
    this.exe = join(program, "Grev.exe");
  }

  async open() {
    this.openedAt = Date.now();
    this.running = start(this.exe, { env: { ...this.env, ...withPort(PAGES) } });
    this.page = await connect(PAGES);
  }

  /** Closes its window, as a person does. */
  async close() {
    this.page.leave();
    execFileSync("taskkill", ["/PID", String(this.running.pid)], { stdio: "ignore" });
    if ((await inTime(this.running.ended, 30_000)) === "no end") {
      throw new Error("Grev was closed, and did not end.");
    }
  }

  /** Goes on with the Grev that the installer has started. */
  async takeUp() {
    const found = await until("Grev, open", () => windowOf(this.exe), 90_000).catch((error) => {
      saw(error.message);
      return "";
    });
    check(found !== "", "The installer starts Grev when it is done.");
    if (found === "") {
      await this.open();
      return;
    }
    const pid = Number(found);
    this.openedAt = Date.now();
    const ended = until("its end", () => !isThere(pid), 3_600_000).then(() => UNKNOWN);
    this.running = { pid, ended };
    try {
      this.page = await connect(PAGES, 20_000);
    } catch {
      // It was not told of the port, so that its pages cannot be worked.
      execFileSync("taskkill", ["/PID", String(pid)], { stdio: "ignore" });
      await until("the end of it", () => !isThere(pid));
      await this.open();
    }
  }

  picture(name) {
    return this.page.picture(join(this.pictures, `${name}.png`));
  }

  log() {
    return readFileSync(join(this.settings, "log.txt"), "utf8");
  }
}

// ---------------------------------------------------------------------------------------
// Papers to be read
// ---------------------------------------------------------------------------------------

/** One page with these lines, as a PDF. */
function pdfOf(lines) {
  const text = lines
    .map((line, at) => `BT /F1 14 Tf 72 ${760 - at * 28} Td (${line}) Tj ET`)
    .join("\n");
  const parts = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    `<< /Length ${text.length} >>\nstream\n${text}\nendstream`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ];
  let file = "%PDF-1.4\n";
  const places = parts.map((part, at) => {
    const place = file.length;
    file += `${at + 1} 0 obj\n${part}\nendobj\n`;
    return `${String(place).padStart(10, "0")} 00000 n \n`;
  });
  const size = `/Size ${parts.length + 1}`;
  return `${file}xref\n0 ${parts.length + 1}\n0000000000 65535 f \n${places.join("")}trailer\n<< ${size} /Root 1 0 R >>\nstartxref\n${file.length}\n%%EOF\n`;
}

/** An invoice as a PDF and a receipt as a photo, from these two made-up sellers. */
export function papers(folder, invoicer, invoiced, shop, paid) {
  const invoice = join(folder, `invoice from ${invoicer}.pdf`);
  const receipt = join(folder, `receipt from ${shop}.jpg`);
  const lines = [invoicer, "Invoice 1042", "Date: 12 January 2027", `Total due: ${invoiced}`];
  writeFileSync(invoice, pdfOf(lines), "latin1");
  const receipted = [shop, "12/01/2027 10:42", "Coffee beans", `TOTAL ${paid}`, "Thank you"];
  atWindow("draw", { File: receipt, Name: receipted.join("|") });
  return [
    { kind: "a PDF", file: invoice, words: [invoicer, invoiced], how: "The text the PDF carries." },
    {
      kind: "a photo",
      file: receipt,
      words: [shop, paid],
      how: "Read from the picture by text recognition.",
    },
  ];
}

/** Adds papers to the book, and sees that Grev has read what they say. */
export async function reads(grev, given) {
  const { page } = grev;
  await page.go("#/documents");
  await page.give(given.map(({ file }) => file));
  await until("word that they are kept", async () =>
    (await page.words("main .register-note")).startsWith("Kept"),
  );
  await page.go("#/documents/all");
  const left = new Map(given.map((paper) => [basename(paper.file), paper]));
  for (let row = 0; left.size > 0; row += 1) {
    await page.press(`tr[data-row-index="${row}"] [data-action="open"]`);
    const drawer = "[role=dialog]";
    const name = await until("its name", () => page.words(`${drawer} .document-file-name`));
    const paper = left.get(name);
    if (paper) {
      const text = await until(
        `what is in ${paper.kind}`,
        () => page.words(`${drawer} .document-text-body`),
        120_000,
      );
      const isRead = paper.words.every((words) => text.includes(words));
      check(isRead, `${paper.kind} is read: “${paper.words.join("”, “")}”.`);
      await page.sees(paper.how);
      left.delete(name);
    }
    await page.escape();
    await until("the end of it", () => page.ask(`!document.querySelector("${drawer}")`));
  }
}

// ---------------------------------------------------------------------------------------
// Updates
// ---------------------------------------------------------------------------------------

/** Has this computer answer as GitHub does: with the list of versions, and with an installer. */
export async function serve(installer, version) {
  const served = { asked: [], signature: "" };
  const name = basename(installer);
  const changelog = readFileSync(join(here, "..", "..", "CHANGELOG.md"), "utf8");
  const server = createServer((request, response) => {
    served.asked.push({ path: request.url, headers: request.headers });
    if (request.url === "/latest.json") {
      const url = `http://127.0.0.1:${PORT}/${name}`;
      const { signature } = served;
      const notes = news(version, changelog);
      response.end(JSON.stringify(listOf({ version, notes, signature, url })));
    } else if (request.url === `/${name}`) {
      response.setHeader("content-length", statSync(installer).size);
      createReadStream(installer).pipe(response);
    } else {
      response.statusCode = 404;
      response.end();
    }
  });
  await new Promise((done) => server.listen(PORT, "127.0.0.1", done));
  return served;
}

const looks = (served) => served.asked.filter(({ path }) => path === "/latest.json").length;

/** Grev asks whether it may look for new versions, and does not look before the yes. */
export async function asksFirst(grev, served, version) {
  const { page } = grev;
  await page.sees("May Grev look for new versions?");
  // Where it may, it looks ten seconds after it was started.
  await sleep(Math.max(0, grev.openedAt + 20_000 - Date.now()));
  check(served.asked.length === 0, "Before the yes, nobody is asked for new versions.");
  await grev.picture("question");
  await page.button("Yes, once a day");
  await page.sees(`Version ${version} of Grev is out.`);
  check(looks(served) === 1 && served.asked.length === 1, "After the yes, one small file is read.");
  const said = Object.entries(served.asked[0].headers).filter(([name]) => name !== "host");
  saw(`Of itself it says: ${said.map((each) => each.join(": ")).join("; ")}.`);
}

/** An update whose signature is wrong is not run. */
export async function refusesTheWrong(grev, served) {
  const { page } = grev;
  const before = hashOf(grev.exe);
  await page.button("See what changed");
  await page.sees("How it is installed");
  await grev.picture("offer");
  check(served.asked.length === 1, "Before “Install” is pressed, nothing is fetched.");
  await page.button("Install");
  await page.sees("is not signed by the makers of Grev");
  await grev.picture("refused");
  await page.escape();
  sure(
    isThere(grev.running.pid) &&
      hashOf(grev.exe) === before &&
      grev.log().includes("refused update.refused") &&
      !grev.log().includes("update.installing"),
    "An update with a wrong signature is refused, and Grev stays as it was.",
  );
}

/** The right one closes Grev and runs. */
export async function takesTheRight(grev, served, version) {
  const { page } = grev;
  const before = looks(served);
  await page.go("#/settings");
  await page.button("Look now");
  await until("a second look", () => looks(served) === before + 1);
  await page.sees(`and version ${version} is out.`);
  await page.button("See what changed");
  await page.sees("How it is installed");
  await page.button("Install");
  const code = await inTime(grev.running.ended, 90_000);
  sure([0, UNKNOWN].includes(code), "An update with the right signature closes Grev.");
}

// ---------------------------------------------------------------------------------------
// What else is to be so
// ---------------------------------------------------------------------------------------

/** A second start brings the window forward that is there. */
export async function startsOnce(grev) {
  const state = () => atWindow("state", { Title: "Grev" });
  atWindow("minimise", { Title: "Grev" });
  const second = start(grev.exe, { env: grev.env });
  const code = await inTime(second.ended, 30_000);
  check(code === 0, "Started a second time, Grev ends by itself.", code);
  await until("Grev's window, not minimised", () => state() !== "minimised");
  await until("it in front", () => state() === "in front", 10_000).catch(() => {});
  const now = state();
  saw(`The window that was there had been minimised, and now it is ${now}.`);
  return now;
}

/** Has Grev keep a key for prices, which is as made up as everything else here. Nothing is fetched. */
export async function keepsAKey(grev) {
  const { page } = grev;
  await page.go("#/investments/prices");
  await page.button("Prices from the internet");
  const field = "[role=dialog] .fetch-key-form input";
  await page.press(field);
  await page.type("made-up");
  await page.button("Save the key");
  await page.sees("The key is saved in Windows Credential Manager.");
  await page.escape();
  saw("Grev keeps a key for prices among Windows' own passwords.");
}

/** The book that was open last is open again, with as many documents in it. */
export const opensAgain = async (grev, documents) => {
  await grev.page.sees(`${documents} documents wait to be reviewed`);
  saw("The book is open again, with its documents.");
};

/** Grev finds nothing wrong with the book. */
export async function findsItWhole(grev) {
  await grev.page.go("#/settings");
  await grev.page.button("Check this book");
  await grev.page.sees("Nothing is wrong.", 60_000);
  saw("Grev checks the book, and nothing is wrong with it.");
}

/** Nothing in the log says whose computer this is, or what is in the book. */
export function saysNoMore(text, names) {
  const line =
    /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ [\d.]+ [a-z_.]+( ([A-Za-z_.]+|-?\d+|\d+(\.\d+)+|[\w\\/.-]+\.rs:\d+))*$/;
  const odd = text.split(/\r?\n/).filter((each) => each !== "" && !line.test(each));
  const named = names.filter((name) => text.toLowerCase().includes(name.toLowerCase()));
  if (odd.length > 0 || named.length > 0) {
    saw(`More than it may: ${[...odd, ...named].join(" | ")}`);
  }
  check(
    odd.length + named.length === 0,
    "The log holds times, versions, codes and numbers, and nothing else.",
  );
}

/** Grev says in a window why it cannot start, and where the books are. */
async function saysWhy(grev, version, code, why, env = {}) {
  const title = "Grev cannot start";
  const stuck = start(grev.exe, { env: { ...grev.env, ...env } });
  const said = await says(title, why);
  atWindow("picture", { Title: title, File: join(grev.pictures, `cannot-${code}.png`) });
  check(
    ["They are in folders of their own", `Grev ${version}, ${code}.`].every((words) =>
      said.includes(words),
    ) && !said.includes(userInfo().username),
    `When it cannot start (${code}), Grev says why in a window, and where the books are.`,
  );
  atWindow("press", { Title: title, Name: "Close" });
  check((await inTime(stuck.ended, 30_000)) === 1, "It ends once that window is closed.");
}

/** It does so where a file of its settings is damaged, and where Windows lacks WebView2. */
export async function saysWhyNot(grev, version) {
  const file = join(grev.settings, "device.json");
  const good = readFileSync(file);
  writeFileSync(file, "This is not what Grev wrote.");
  try {
    await saysWhy(grev, version, "start.damaged", "device.json");
  } finally {
    writeFileSync(file, good);
  }
  const nothing = mkdtempSync(join(tmpdir(), "no-webview2-"));
  const without = { WEBVIEW2_BROWSER_EXECUTABLE_FOLDER: nothing };
  await saysWhy(grev, version, "start.no_pages", "WebView2", without);
}

// ---------------------------------------------------------------------------------------
// Installing and removing
// ---------------------------------------------------------------------------------------

const UNINSTALL = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Grev";
const NOTES = "HKCU\\Software\\Escher Labs\\Grev";
const CONTAINERS =
  "HKCU\\Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppContainer\\Mappings";
/** As Grev and its uninstaller name it. */
const KEY = "EODHD price key.Grev";

const run = (program, ...args) => spawnSync(program, args, { encoding: "utf8" });

const registered = (key, name) =>
  / {4}REG_\w+ {4}(.*)/.exec(run("reg", "query", key, "/v", name).stdout)?.[1].trim();

/** The places on this computer that Grev is found in. */
const places = () => {
  const { APPDATA: roaming, LOCALAPPDATA: local } = process.env;
  return {
    program: join(local, "Grev"),
    settings: join(roaming, APP),
    pages: join(local, APP),
    books: join(homedir(), "Grev"),
    startMenu: join(roaming, "Microsoft", "Windows", "Start Menu", "Programs", "Grev.lnk"),
    desktop: join(homedir(), "Desktop", "Grev.lnk"),
  };
};

/** What there is of Grev on this computer. */
function traces() {
  const { program, settings, pages, startMenu, desktop } = places();
  const listed = run("reg", "query", CONTAINERS, "/s", "/f", `${APP}.reader`, "/d");
  const all = {
    program: existsSync(program),
    "entry in the list of apps": registered(UNINSTALL, "DisplayVersion") !== undefined,
    "shortcut in the Start menu": existsSync(startMenu),
    "shortcut on the desktop": existsSync(desktop),
    "reader's container": listed.status === 0,
    settings: existsSync(settings),
    "pages' own folder": existsSync(pages),
    "key for prices": run("cmdkey", "/list").stdout.includes(KEY),
    "installer's own notes": run("reg", "query", NOTES).status === 0,
  };
  return Object.keys(all).filter((name) => all[name]);
}

async function leaves(when, expected) {
  const is = () => traces().join(", ") === expected.join(", ");
  await until(when, is).catch(() => saw(`${when} there is: ${traces().join(", ")}.`));
  check(is(), `${when} there is of Grev: ${expected.join(", ") || "nothing"}.`);
}

/** Goes through the installer's windows. */
async function installByHand(installer, pictures) {
  const title = "Grev Setup";
  const setup = start(installer, { env: withPort(PAGES) });
  const step = async (name, words, button, ms) => {
    const said = await says(title, words, ms);
    atWindow("picture", { Title: title, File: join(pictures, `install-${name}.png`) });
    atWindow("press", { Title: title, Name: button });
    return said;
  };
  await step("1-welcome", "Welcome to Grev Setup", "Next >");
  const where = await step("2-folder", "Destination Folder", "Next >");
  check(where.includes(places().program), "It goes into a folder of the person's own.");
  // Where Windows lacks WebView2, the installer fetches that first.
  await step("3-done", "Setup was completed successfully", "Next >", 300_000);
  const last = await step("4-last", "Completing Grev Setup", "Finish");
  check(
    last.includes("CheckBox On: Run Grev") &&
      last.includes("CheckBox On: Put a shortcut on the desktop"),
    "Its last page offers to start Grev, and a shortcut on the desktop.",
  );
  const code = await inTime(setup.ended, 60_000);
  check(code === 0, "The installer ends without a fault.", code);
}

const installQuietly = (installer) =>
  sure(run(installer, "/S").status === 0, `${basename(installer)} installs without a window.`);

/** Goes through the uninstaller's windows, and has the settings cleared too. */
async function removeByHand(program, pictures) {
  const title = "Grev Uninstall";
  start(join(program, "uninstall.exe"));
  await says(title, "Clear Grev's settings too. Your books are never removed.");
  atWindow("tick", { Title: title, Name: "Clear Grev's settings" });
  atWindow("picture", { Title: title, File: join(pictures, "remove-1-question.png") });
  atWindow("press", { Title: title, Name: "Uninstall" });
  await says(title, "Uninstall was completed successfully");
  atWindow("picture", { Title: title, File: join(pictures, "remove-2-done.png") });
  atWindow("press", { Title: title, Name: "Close" });
}

async function main(folder) {
  const version = workspaceVersion();
  const [older, newer] = [OLDER, version].map((each) => join(folder, `Grev_${each}_x64-setup.exe`));
  const pictures = join(folder, "pictures");
  mkdirSync(pictures, { recursive: true });
  const { program, settings, books } = places();
  const grev = new Grev({ program, settings, pictures });
  const [installed, used, notes] = [
    [
      "program",
      "entry in the list of apps",
      "shortcut in the Start menu",
      "shortcut on the desktop",
    ],
    ["settings", "pages' own folder", "key for prices"],
    "installer's own notes",
  ];

  mkdirSync(tmpdir(), { recursive: true });
  sure(
    !run("whoami", "/groups").stdout.includes("S-1-5-32-544"),
    `${PERSON}, who does all of this, is no administrator.`,
  );
  await leaves("Before it is installed,", []);
  sure(!existsSync(books), "There are no books either.");
  check(
    readFileSync(newer).includes('level="asInvoker"'),
    "The installer asks for no administrator.",
  );

  await installByHand(older, pictures);
  await grev.takeUp();
  sure(versionOf(grev.exe) === OLDER, `Version ${OLDER} is installed, and open.`);

  const served = await serve(newer, version);
  served.signature = readFileSync(join(folder, "refused.sig"), "utf8").trim();
  const { page } = grev;
  await page.sees("Open a book or start a new one");
  await grev.picture("start");
  await page.button("Start a new book");
  await until("the field for its name", () =>
    page.ask('document.activeElement?.matches("[role=dialog] input")'),
  );
  await page.type(BOOK);
  await page.button("Create the book");
  await until("the book", () => existsSync(join(books, BOOK, "book.db")));
  saw(`A new book is in ${BOOK}, in the folder Grev of the person's own.`);

  const files = mkdtempSync(join(tmpdir(), "papers-"));
  await reads(grev, papers(files, "Quill and Sons Ltd", "118.40", "HARBOUR CAFE", "11.90"));
  await grev.picture("documents");
  await asksFirst(grev, served, version);
  await refusesTheWrong(grev, served);

  served.signature = readFileSync(join(folder, "accepted.sig"), "utf8").trim();
  await takesTheRight(grev, served, version);
  try {
    // The small window is there for some seconds only.
    const small = join(pictures, "updating.png");
    atWindow("picture", { Title: "Grev Setup", File: small, Seconds: 10 });
  } catch {
    saw("The installer's small window was gone before its picture could be taken.");
  }
  await grev.takeUp();
  sure(
    versionOf(grev.exe) === version && registered(UNINSTALL, "DisplayVersion") === version,
    `Version ${version} is installed now.`,
  );
  await opensAgain(grev, 2);
  await reads(grev, papers(files, "Osier Bindery", "74.05", "MILL LANE BAKERY", "6.35"));
  await keepsAKey(grev);
  await leaves("After it was used,", [...installed, "reader's container", ...used, notes]);

  const state = await startsOnce(grev);
  check(state === "in front", "So it came forward.", state);
  await findsItWhole(grev);
  await grev.picture("settings");
  await grev.page.button("Copy details for a report");
  await grev.page.sees("Copied").catch(() => {});
  const names = [userInfo().username, BOOK, "Quill", "Harbour", "Osier", "Bakery", "118.40"];
  const copied = powershell("-Command", "Get-Clipboard -Raw");
  check(
    copied.includes(`Grev ${version}`) && names.every((name) => !copied.includes(name)),
    "The details for a report can be copied, and name nobody.",
  );
  await grev.close();

  const before = filesIn(books);
  sure(run(join(program, "uninstall.exe"), "/S").status === 0, "Grev is removed without a window.");
  await leaves("Then", [...used, notes]);
  check(filesIn(books) === before, "The book is there, and every file in it is as it was.");

  installQuietly(newer);
  await grev.open();
  await opensAgain(grev, 4);
  await grev.close();
  await saysWhyNot(grev, version);

  const last = filesIn(books);
  const log = grev.log();
  saysNoMore(log, names);
  await removeByHand(program, pictures);
  await leaves("Removed with its settings,", []);
  check(filesIn(books) === last, "The book is still there, and every file in it is as it was.");
  if (wrong.length > 0) {
    throw new Error(`Not everything is so: ${wrong.join(" ")}`);
  }
  return `${seen.join("\n")}\n\nIts log, before that was cleared:\n${log}`;
}

/** Says something on the run's page, where everybody can read it. */
function tell(kind, words) {
  const line = words.replaceAll("%", "%25").replaceAll("\r", "").replaceAll("\n", "%0A");
  console.log(`::${kind} title=Trial on a clean Windows::${line}`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [, , given] = process.argv;
  if (userInfo().username !== PERSON || !given) {
    throw new Error(
      "This removes Grev and clears its settings. It is for person.ps1, on GitHub's computers only.",
    );
  }
  const folder = resolve(given);
  try {
    tell("notice", await main(folder));
    process.exit(0);
  } catch (error) {
    const log = join(places().settings, "log.txt");
    const parts = {
      "Before that": () => seen.join("\n"),
      "The log": () => (existsSync(log) ? readFileSync(log, "utf8") : "There is none."),
      "On the screen": () => {
        atWindow("screen", { File: join(folder, "pictures", "as-it-stopped.png") });
        return atWindow("windows");
      },
    };
    const said = Object.entries(parts).map(([title, ask]) => {
      try {
        return `${title}:\n${ask()}`;
      } catch (reason) {
        return `${title}: not to be had, as ${reason.message}`;
      }
    });
    tell("error", [error.message, ...said].join("\n\n"));
    process.exit(1);
  }
}
