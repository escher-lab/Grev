// Finds out which texts have to be given for each crate and package that ships. A text that many
// share is given once, and beside each name stands only what is its own: whose it is.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { basename, join } from "node:path";

export const read = (path) => readFileSync(path, "utf8").replace(/\r\n?/g, "\n").trimEnd();

/** By name, the same on every computer. */
export const byName = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

// What each licence says that no other does. Where makers let one choose, Grev takes the first of
// these that they give.
const SAYS = new Map([
  ["MIT", /Permission is hereby granted, free of charge, to any person obtaining a copy/i],
  ["Apache-2.0", /Apache License Version 2\.0, January 2004/i],
  ["BSD-3-Clause", /may (not )?be used to endorse or promote products derived/i],
  ["BSD-2-Clause", /Redistribution and use in source and binary forms, with or without/i],
  ["ISC", /with or without fee is hereby granted, provided that the above copyright/i],
  ["Zlib", /In no event will the authors be held liable for any damages arising from the use/i],
  ["Unicode-3.0", /UNICODE LICENSE V3/],
  ["MPL-2.0", /Mozilla Public License,? Version 2\.0/i],
  ["0BSD", /with or without fee is hereby granted\. /i],
  ["CC0-1.0", /CC0 1\.0 Universal/i],
  ["Unlicense", /This is free and unencumbered software released into the public domain/i],
  ["OFL-1.1", /SIL OPEN FONT LICENSE Version 1\.1/i],
]);

const LICENCE_FILE = /^(licen[cs]e|copying|unlicen[cs]e|ofl)/i;

// What others made that is inside a crate, in a file of its own. It goes with every copy.
const PARTS_OF_OTHERS = /^(notice|licen[cs]e-third-party)/i;

// A line that says whose something is. In most licences it is the only one that differs.
const WHOSE = /^\W*(Copyright|COPYRIGHT)\s+(\([cC]\)|©|\d{4}|[Tt]he [A-Z]|[A-Z][a-z])/;

// A line that only names the licence that follows.
const TITLE = /^\W*(the )?(mit|isc|zlib|bsd[ \w-]*)( licen[cs]e)?( \([\w -]+\))?\W*$/i;

// The words of a text, without what makers write in different ways.
const words = (text) =>
  text
    .replace(/[“”]/g, '"')
    .replace(/[‘’]/g, "'")
    .replace(/https:/g, "http:")
    .replace(/[\s=*/]+/g, " ")
    .replace(/\W+$/, "")
    .trim();

const TERMS_END = "END OF TERMS AND CONDITIONS";

/** The files that come with a crate or a package, by name, with those in a folder for licences. */
export function filesIn(folder) {
  return readdirSync(folder)
    .sort(byName)
    .flatMap((name) => {
      const path = join(folder, name);
      if (statSync(path).isDirectory()) {
        return /^licen[cs]es?$/i.test(name)
          ? readdirSync(path)
              .sort(byName)
              .map((file) => join(path, file))
          : [];
      }
      return LICENCE_FILE.test(name) || PARTS_OF_OTHERS.test(name) ? [path] : [];
    });
}

/** The licences that something is given under, from what its makers state: one for each thing that
 *  has to be kept to, as MIT for "MIT OR Apache-2.0". */
function chosen(stated, given) {
  return stated.split(/\s+AND\s+/).map((part) => {
    const choice = part.replace(/^\(|\)$/g, "").split(/\s*\/\s*|\s+OR\s+/);
    const known = [...SAYS.keys()].filter((name) => choice.includes(name));
    return known.find((name) => given.has(name)) ?? known[0] ?? choice[0];
  });
}

/** Every text that has to be given, each with a number to name it by. */
export class Texts {
  #texts = new Map();
  #standard = new Map();

  /** The wording of a licence, for those whose makers do not send it along. */
  standard(licence, text) {
    this.#standard.set(licence, text);
  }

  /** Takes up what has to be given for `name`, and answers how to say so. `files` is a list of
   *  `{ file, text }`. */
  describe({ name, files, stated, authors }) {
    const given = new Map();
    for (const { text } of files.filter(({ file }) => LICENCE_FILE.test(file))) {
      for (const [licence, says] of SAYS) {
        // The licence with three clauses says all that the one with two does.
        const more = licence === "BSD-2-Clause" && given.get("BSD-3-Clause") === text;
        if (says.test(words(text)) && !more && !given.has(licence)) {
          given.set(licence, text);
        }
      }
    }
    const licences = chosen(stated, given).map((licence) => {
      const text = given.get(licence) ?? this.#standard.get(licence);
      if (!text) {
        throw new Error(`${name} is under ${licence}, and its text is nowhere to be found.`);
      }
      const whose = given.has(licence) ? whoseIs(text) : [`By ${authors}`];
      return { licence, text: this.#take(licence, text, name), whose };
    });
    const parts = files.filter(({ file }) => PARTS_OF_OTHERS.test(file)).map(({ text }) => text);
    return { name, licences, parts };
  }

  #take(licence, text, name) {
    const lines = text.split("\n").filter((line) => !WHOSE.test(line) && !TITLE.test(line));
    const same = lines.join("\n").trim();
    // After the terms of Apache's licence comes a model of a notice, which binds nobody.
    const [terms, after = ""] = same.split(TERMS_END);
    const key = words(licence === "Apache-2.0" && after.length < 1600 ? terms : same);
    const known = this.#texts.get(key);
    if (known) {
      known.names.push(name);
      return known;
    }
    const entry = {
      number: this.#texts.size + 1,
      licence,
      whole: text.trim(),
      same,
      names: [name],
    };
    this.#texts.set(key, entry);
    return entry;
  }

  all() {
    return [...this.#texts.values()];
  }
}

function whoseIs(text) {
  return text
    .split("\n")
    .filter((line) => WHOSE.test(line))
    .map((line) => line.replace(/^\W+/, "").replace(/\s+/g, " ").trim());
}

/** The files at `paths`, as `describe` takes them. */
export const opened = (paths) => paths.map((path) => ({ file: basename(path), text: read(path) }));
