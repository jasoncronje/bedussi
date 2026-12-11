#!/usr/bin/env node
// Runs the TypeScript sources through tsx, so the shared client
// (@bedussi/hub-client, shipped as .ts) needs no build step.
import { register } from "tsx/esm/api";

register();
const { main } = await import("../src/cli.ts");
const code = await main(process.argv.slice(2));
// The server keeps running on stdio; the other commands exit when done.
if (process.argv[2] !== undefined && process.argv[2] !== "serve") process.exit(code);
else if (code !== 0) process.exit(code);
