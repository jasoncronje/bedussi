// Unit tests for the pure parts of src/hub. Run: node --test src/hub/
// (Node strips the types; these modules import nothing from React Native.)

import assert from "node:assert/strict";
import { test } from "node:test";

import { PairingInputError, describeHubError } from "./errors.ts";
import { deviceName, hostKey, isFingerprint, parseStoredHub, serializeHub, type StoredHub } from "./storage.ts";

const hub: StoredHub = {
  host: "192.168.1.50",
  port: 8790,
  fp: "a1b2c3d4".repeat(8),
  token: "0f".repeat(32),
  name: "Bedroom",
};

test("a stored hub round-trips", () => {
  assert.deepEqual(parseStoredHub(serializeHub(hub)), hub);
});

test("the stored shape is versioned and has exactly these fields", () => {
  assert.deepEqual(Object.keys(JSON.parse(serializeHub(hub))), ["v", "host", "port", "fp", "token", "name"]);
});

test("bad or foreign storage reads as unpaired", () => {
  const ok = JSON.parse(serializeHub(hub));
  for (const bad of [
    null,
    "",
    "not json",
    "[]",
    JSON.stringify({ ...ok, v: 2 }),
    JSON.stringify({ ...ok, host: " " }),
    JSON.stringify({ ...ok, port: 0 }),
    JSON.stringify({ ...ok, port: 70000 }),
    JSON.stringify({ ...ok, port: "8790" }),
    JSON.stringify({ ...ok, fp: "A1B2C3D4".repeat(8) }),
    JSON.stringify({ ...ok, fp: "abc" }),
    JSON.stringify({ ...ok, token: "xyz" }),
  ]) {
    assert.equal(parseStoredHub(bad), null, String(bad));
  }
});

test("a missing name falls back to the host", () => {
  const { name: _name, ...rest } = hub;
  assert.equal(parseStoredHub(JSON.stringify({ v: 1, ...rest }))?.name, "192.168.1.50");
});

test("fingerprints are 64 lower-case hex", () => {
  assert.ok(isFingerprint("0".repeat(64)));
  assert.ok(!isFingerprint("0".repeat(63)));
  assert.ok(!isFingerprint("G".repeat(64)));
  assert.ok(!isFingerprint(undefined));
});

test("host keys ignore case and IPv6 brackets", () => {
  assert.equal(hostKey("Pod.Local", 8790), "pod.local:8790");
  assert.equal(hostKey("[fe80::1]", 8790), hostKey("fe80::1", 8790));
});

test("device names fit the hub's 1-64 printable characters", () => {
  assert.equal(deviceName("Pixel 8"), "Android (Pixel 8)");
  assert.equal(deviceName(""), "Android");
  assert.equal(deviceName(undefined), "Android");
  assert.equal(deviceName("Pixelé \n 9"), "Android (Pixel 9)");
  const long = deviceName("x".repeat(200));
  assert.equal(long.length, 64);
  assert.ok(long.endsWith(")"));
});

function httpError(name: string, status: number): Error {
  return Object.assign(new Error(`hub answered ${status}`), { name, status });
}

test("errors become one short sentence", () => {
  assert.match(describeHubError(httpError("HubForbiddenError", 403), "pair"), /code didn't work/);
  assert.match(describeHubError(httpError("HubUnauthorizedError", 401)), /Pair it again/);
  assert.match(describeHubError(httpError("HubConflictError", 409)), /control of the bed/);
  assert.match(describeHubError(httpError("HubBadGatewayError", 502)), /can't reach the bed/);
  assert.match(describeHubError(httpError("HubServerError", 500)), /had a problem/);
  const net = Object.assign(new Error("could not reach the hub: timeout"), { name: "HubNetworkError" });
  assert.match(describeHubError(net), /same network/);
  const cert = Object.assign(new Error("could not reach the hub"), {
    name: "HubNetworkError",
    cause: new Error("the hub's certificate does not match the paired one"),
  });
  assert.match(describeHubError(cert, "pair"), /certificate doesn't match/);
  assert.match(describeHubError(Object.assign(new Error("x"), { code: "ERR_HUB_PROBE" })), /at that address/);
  assert.equal(describeHubError(new PairingInputError("The code is 6 digits.")), "The code is 6 digits.");
  assert.match(describeHubError("??"), /Something went wrong/);
});
