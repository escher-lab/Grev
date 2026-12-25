// Times managing accounts on a big book, from the engine itself, over the development server:
// adding one, with and without an opening balance, changing, moving, closing, reopening and
// deleting it, what uses the busiest account, and the register's first answer after an account was
// changed, which has it read its rows again. Everything is undone at the end.
//
//   1. grev sample <dir>                      a book of 100,000 transactions
//   2. grev serve <dir> --port 4329           an optimized build of the command line
//   3. node tools/perf/measure-accounts.mjs [port]
//
// It prints JSON, in milliseconds, each a whole round trip on this computer: the first of several,
// then the least, the middle one and the most.

const base = `http://127.0.0.1:${process.argv[2] ?? "4329"}/api`;
const BUSY = "Assets:Checking";
const TIMES = 15;

async function call(path, body) {
  const started = performance.now();
  const response = await fetch(`${base}${path}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const answer = await response.json();
  if (!response.ok) {
    throw new Error(JSON.stringify(answer));
  }
  return { ms: performance.now() - started, answer };
}

const timed = {};
function note(what, ms) {
  timed[what] ??= [];
  timed[what].push(ms);
}

let written = 0;
async function change(what, command) {
  const { ms, answer } = await call("/dispatch", command);
  if (answer.changeSet === null) {
    throw new Error(`${command.type} changed nothing`);
  }
  written += 1;
  note(what, ms);
  return answer.result.id;
}

const register = (offset) =>
  call("/query", { type: "register", account: BUSY, filter: "", offset, limit: 200 });
const uses = (account) => call("/query", { type: "accountUses", account });

const today = new Date().toISOString().slice(0, 10);
const add = (name, extra = {}) => ({
  type: "createAccount",
  name,
  parent: "Assets",
  placeholder: false,
  ...extra,
});

// The first answers after the book opens, set apart from the rest.
const first = { register: (await register(99_800)).ms, uses: (await uses(BUSY)).ms };

for (let run = 0; run < TIMES; run++) {
  const plain = await change("add", add(`Measured ${run}`));
  const full = await change(
    "add with an opening balance",
    add(`Measured full ${run}`, { opening: { amount: "125.00", date: today } }),
  );
  await change("change its name", { type: "editAccount", account: plain, name: `Timed ${run}` });
  await change("move to the first place", { type: "moveAccount", account: plain, position: 0 });
  await change("close", { type: "closeAccount", account: plain });
  await change("reopen", { type: "reopenAccount", account: plain });
  await change("delete", { type: "deleteAccount", account: plain });
  note("what uses the busiest account", (await uses(BUSY)).ms);
  note("what uses a new account", (await uses(full)).ms);
}

for (let run = 0; run < 5; run++) {
  await register(99_800);
  await change("describe the busiest account", {
    type: "editAccount",
    account: BUSY,
    description: `Measured ${run}`,
  });
  note("the register, after that", (await register(99_800)).ms);
  const groceries = "Expenses:Groceries";
  const id = await change("rename an account the register names", {
    type: "editAccount",
    account: groceries,
    name: "Food",
  });
  note("the register, after a rename", (await register(99_800)).ms);
  await change("rename it back", { type: "editAccount", account: id, name: "Groceries" });
}

while (written > 0) {
  await call("/dispatch", { type: "undo" });
  written -= 1;
}

const tenths = (ms) => Math.round(ms * 10) / 10;
const report = {
  first: Object.fromEntries(Object.entries(first).map(([k, ms]) => [k, tenths(ms)])),
};
for (const [what, all] of Object.entries(timed)) {
  const sorted = [...all].sort((a, b) => a - b).map(tenths);
  report[what] = {
    first: tenths(all[0]),
    least: sorted[0],
    middle: sorted[Math.floor(sorted.length / 2)],
    most: sorted[sorted.length - 1],
  };
}
console.log(JSON.stringify(report, null, 2));
