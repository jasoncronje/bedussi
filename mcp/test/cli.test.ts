import { describe, expect, it } from "vitest";
import { clientName } from "../src/cli.js";

describe("clientName", () => {
  it("names the client after this computer, within the hub's 64 printable characters", () => {
    expect(clientName("alex-mbp.local")).toBe("MCP (alex-mbp)");
    expect(clientName("")).toBe("MCP (computer)");
    expect(clientName("x".repeat(100))).toHaveLength(64);
  });
});
