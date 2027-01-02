import { ask, text } from "./core.ts";

/**
 * The tool as an MCP server, for a program with its own way to the client. The command
 * `date-wrangler-mcp` is this one over the standard input and output.
 *
 * ```ts
 * const server = new McpServer();
 * const answer = server.answer(message);   // both are JSON, and null means that no answer is due
 * ```
 */
export class McpServer {
  #opened: string | null = null;

  /** The answer to one message of the client, or null if none is due. */
  answer(message: string): string | null {
    const [answer, opened] = ask<[string | null, string | null]>("mcp", text(message, "message"), { opened: this.#opened });
    this.#opened = opened;
    return answer;
  }
}
