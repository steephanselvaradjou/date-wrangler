/** `date-wrangler-mcp`: the tool over MCP, on the standard input and output. */

import { McpServer } from "../mcp.ts";
import "../runtime/loader.node.ts";

const server = new McpServer();

function serve(line: string): void {
  const answer = server.answer(line);
  if (answer !== null) process.stdout.write(`${answer}\n`);
}

// The client has gone, which is how it ends.
process.stdout.on("error", () => process.exit(0));
process.stdin.setEncoding("utf8");
let waiting = "";
for await (const part of process.stdin) {
  // `readline` also cuts at U+2028, which JSON can have in it.
  const lines = (waiting + part).split("\n");
  waiting = lines.pop() ?? "";
  lines.forEach(serve);
}
if (waiting) serve(waiting);
