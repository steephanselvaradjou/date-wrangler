# date-wrangler

Turns the dates people write, such as `Q1 FY25`, `last 3 months`, `since March` or `15-20 Mar`, into exact
ranges that can go straight into a query. For JavaScript and TypeScript, in Node.js and in browsers.

```ts
import { parse, parseOne } from "date-wrangler";

const today = "2026-10-08";
const [first, second] = parse("revenue for Q1 FY25 vs last month", { today });

first.text;                  // "Q1 FY25"
first.range.start;           // "2024-04-01"
first.range.end;             // "2024-07-01": the first day after it
first.range.endInclusive;    // "2024-06-30": the last day in it
second.range.start;          // "2026-09-01"
second.joinedBy;             // "compare"

parseOne("since March", { today }).range.end;    // null: it has no end
```

Days are texts such as `"2026-10-08"`, because a `Date` is a moment and is another day in another time zone.
Wherever a day is asked for, a `Date` can be given too, and is the day it has where the program runs.

What is read, and what is left alone on purpose, is in
[the documentation of the library](https://github.com/steephanselvaradjou/date-wrangler#what-it-understands).

## Today

Without `today` it is the day where the program runs. On a server that is seldom the day of the person who asks, so
give their time zone, or their day:

```ts
import { parseOne } from "date-wrangler";

const now = new Date("2026-10-08T20:00:00Z");
parseOne("today", { today: now, timeZone: "Asia/Kolkata" }).start;       // "2026-10-09"
parseOne("today", { today: now, timeZone: "America/New_York" }).start;   // "2026-10-08"
```

## Settings

```ts
import { FiscalCalendar, parseOne, WranglerConfig } from "date-wrangler";

const today = "2026-10-08";
const config = new WranglerConfig({
  fiscal: FiscalCalendar.usFederal(),    // or { startMonth: 10 }. April to March by default
  yearBasis: "fiscal",                   // what "2024" and "Q1" are. "calendar" by default
  dateOrder: "MDY",                      // "DMY" by default
  weekStartsOn: 6,                       // Sunday. 0, Monday, by default
});

parseOne("Q1 2024", { today, config }).start;        // "2023-10-01"
parseOne("03/04/2024", { today, config }).start;     // "2024-03-04"
parseOne("Q1 2024", { today }).start;                // "2024-01-01"
```

Settings can be a plain object too, `{ config: { yearBasis: "fiscal" } }`. For many calls, make a `WranglerConfig` once.

**Weekdays are numbered from Monday, 0, to Sunday, 6**, as in the other packages of the library, and not as
`Date.getDay()` does it. That is so for `weekStartsOn` and `weekend`.

## Ranges

```ts
import { DateRange, parseOne, SqlDialect } from "date-wrangler";

const { range } = parseOne("Q1 FY25");
range.days;                                      // 91
range.sql("order_date");                         // "order_date >= '2024-04-01' AND order_date < '2024-07-01'"
range.sql("date", { dialect: SqlDialect.oracle() });    // "\"DATE\" >= DATE '2024-04-01' AND \"DATE\" < DATE '2024-07-01'"
range.split("month").map((month) => month.start);       // ["2024-04-01", "2024-05-01", "2024-06-01"]
range.previous().start;                          // "2024-01-01"
range.yearEarlier().start;                       // "2023-04-01"
range.contains("2024-06-30");                    // true
range.businessDays({ holidays: ["2024-05-01"] });       // 64

DateRange.fromJSON(JSON.parse(JSON.stringify(range))).equals(range);    // true
```

`sql` writes the dates, which hold nothing but digits and hyphens, and the column as you gave it: take that from your
own program and never from a user. There are also `shift`, `intersection`, `union`, `hull`, `difference`, `overlaps`,
`covers`, `clamp` and `iterDays`, and `calendars` has the arithmetic itself, such as `calendars.addBusinessDays`.

## Why something was not read

```ts
import { diagnose } from "date-wrangler";

const { matches, diagnostics } = diagnose("sales 5000 years ago", { today: "2026-10-08" });
matches.length;             // 0
diagnostics[0].text;        // "5000 years ago"
diagnostics[0].reason;      // says why, in words
```

Each match has a `confidence`. A period without its year has 0.7, `YEAR_GUESSED`, because the year was worked out from today.

## Writing the dates into a text

```ts
import { formatIso, makeFormatter, parseOne, substitute } from "date-wrangler";

const today = "2026-10-08";
substitute("sales of Q4", { today });                       // "sales of October 2026 to December 2026"
substitute("sales of Q4", { today, keepText: true });       // "sales of Q4 (October 2026 to December 2026)"

const formatter = makeFormatter({ dateFormat: "%d/%m/%Y", closed: "{start} - {end}" });
substitute("sales of Q4", { today, formatter });            // "sales of 01/10/2026 - 31/12/2026"
formatIso(parseOne("Q1 FY25").range);                       // "2024-04-01/2024-07-01": the first day after it
```

## A tool for AI agents

A model is poor at date arithmetic. `tool` is the library as one tool for it, `resolve_dates`:

```ts
import { tool } from "date-wrangler";

tool.definition().name;                  // "resolve_dates": with its description and JSON Schema
const answer = tool.call({ text: "sales on 3/4/24", today: "2026-10-08" });    // as the model sent it
answer.matches[0].first_day;             // "2024-04-03"
answer.assumptions[0].setting;           // "date_order": nobody gave it, and it changed the answer
```

A `ToolInputError` says what is wrong with a call, in words for the model. Give your organisation's settings as
`tool.call(args, { config })`, and `describe(config)` tells them in plain words for the prompt.

Places in the answer of the tool are counted in characters, as in every package of the library, and not in the UTF-16
units of JavaScript: they differ after an emoji. `match.span` of `parse` is in UTF-16 units, for `text.slice(...match.span)`.

### An MCP server

`npx -y -p date-wrangler date-wrangler-mcp` serves the tool to a client such as an editor or a chat program:

```json
{ "mcpServers": { "date-wrangler": { "command": "npx", "args": ["-y", "-p", "date-wrangler", "date-wrangler-mcp"] } } }
```

[Its options](https://github.com/steephanselvaradjou/date-wrangler#an-mcp-server) are the settings of your organisation.
For another way to the client than standard input and output, `new McpServer().answer(message)` answers one message.

## Command line

```bash
npx date-wrangler "revenue for Q1 FY25 vs last month"
npx date-wrangler --json --year-basis fiscal "Q1"
```

## Loading

The core is a WebAssembly file of about 520 KB with Brotli, or 700 KB with gzip. In Node.js it is read at the first
call, from beside the script. For browsers it is inside the script, which works with every bundler and without one, and
makes the script about 710 KB with Brotli, or 960 KB with gzip. In both there is nothing to set up.

A program for Node.js that is itself packed into one file, as many serverless functions are, no longer has the core
beside it. Import `date-wrangler/inline` there, which is the same with the core inside.

To load it yourself, and download a quarter less, use the slim entry:

```ts
import { init, parse } from "date-wrangler/slim";
import address from "date-wrangler/date-wrangler.wasm?url";    // as Vite writes it

await init(address);
```

A page with a content security policy has to allow `'wasm-unsafe-eval'`, whichever way it is loaded.

A phrase takes about 0.03 ms, and a text of 9,000 characters about 3 ms. The first call takes about 0.1 s, because the
core is loaded and its patterns are set up then. Where that matters, read something before the first user does. A
browser does nothing else while it reads, so use a Web Worker for very long texts.

## Errors

A value that cannot be, such as a month 13, is a `RangeError`, and what is of the wrong type or an option that does not
exist is a `TypeError`. `DateRangeOverflow` (past the years 1 to 9999), `UnresolvableSpec` and `ToolInputError` are
`RangeError`s. A text without dates is no error: it has no matches.

## More

The rules are those of the [Python package](https://pypi.org/project/date-wrangler/): one core, written in Rust, does
the work in both, and they give the same answers. The
[documentation](https://github.com/steephanselvaradjou/date-wrangler#readme) shows them in Python. The names here are the
same in camelCase. The JSON has the same names and values, but for `span`, which counts characters there.

## Building it

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked    # the version in crates/date-wrangler-wasm
npm install
npm run build && npm test && npm run test:package
```
