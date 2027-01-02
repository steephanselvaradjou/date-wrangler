/** The way to the Rust core, whichever form of it an entry has connected. */

import { errorFrom } from "./errors.ts";

/** What answers: `ask` in crates/date-wrangler-wasm/src/lib.rs. */
export type Engine = (question: string, text: string, given: string, config: string) => string;

let engine: Engine = () => {
  throw new Error("date-wrangler/slim is not loaded yet: await init() before the first call");
};

export function connect(core: Engine): void {
  engine = core;
}

/** As JSON. Half a surrogate pair, which Rust's text cannot hold, is one "\ufffd", as in a text. */
export function json(given: object): string {
  const text = JSON.stringify(given);
  if (!text.includes("\\ud")) return text;
  return text.replace(/\\(?:\\|ud[89a-f][\da-f]{2})/g, (found) => (found === "\\\\" ? found : "\ufffd"));
}

/** `config` is the settings as JSON, or nothing for the usual ones. */
export function ask<T>(question: string, text = "", given?: object, config = ""): T {
  const answer = JSON.parse(engine(question, text, given ? json(given) : "", config));
  if (answer !== null && typeof answer === "object" && answer.error?.kind) throw errorFrom(answer.error);
  return answer as T;
}

export function text(value: unknown, name: string): string {
  if (typeof value === "string") return value;
  throw new TypeError(`${name} must be a string, got ${value === null ? "null" : typeof value}`);
}

/**
 * The options that were given, without those that are undefined. One with an unknown name is an
 * error, since to leave it out could change the answer: `date_order`.
 */
export function options<T extends object>(given: T | null | undefined, known: readonly (keyof T)[], name: string): T {
  if (given === null || given === undefined) return {} as T;
  if (typeof given !== "object") throw new TypeError(`${name} takes its options as an object, not ${typeof given}`);
  const said = {} as T;
  for (const key of Object.keys(given) as (keyof T & string)[]) {
    if (!known.includes(key)) {
      throw new TypeError(`${name} has no option ${JSON.stringify(key)}: it has ${known.join(", ")}`);
    }
    if (given[key] !== undefined) said[key] = given[key];
  }
  return said;
}

/** The items of a list. Text is a list of letters, which nobody means. */
export function list<T>(items: Iterable<T>, name: string): T[] {
  if (typeof items === "string" || typeof items?.[Symbol.iterator] !== "function") {
    throw new TypeError(`${name} must be a list`);
  }
  return [...items];
}
