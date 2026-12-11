// Unit tests for the level-to-degrees conversion, which must match the hub
// (crates/bedussi-hub/src/level.rs) and iOS (BedussiKit ModelTests.swift).
// Run: node --test src/design/

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  celsiusOf,
  fahrenheitOf,
  formatLevel,
  levelOfCelsius,
  levelOfFahrenheit,
  roundHalfAway,
  stepped,
  tapAmount,
  unitStep,
  unitValue,
  type TemperatureUnit,
} from "./format.ts";

const near = (actual: number, expected: number) =>
  assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} is not ${expected}`);

const limits = { minLevel: -100, maxLevel: 100 };

test("levels map to the hub's measured degrees", () => {
  assert.equal(celsiusOf(0), 27.0);
  near(celsiusOf(50), 36.2);
  near(celsiusOf(-50), 21.0);
  near(fahrenheitOf(0), 80.6);
  near(fahrenheitOf(50), 97.16);
  near(fahrenheitOf(-50), 69.8);
  // Extrapolated ends, and the hub's clamp.
  near(celsiusOf(-100), 15.0);
  near(celsiusOf(100), 45.4);
  assert.equal(celsiusOf(500), celsiusOf(100));
  assert.equal(celsiusOf(-500), celsiusOf(-100));
});

test("degrees map to levels as on the hub", () => {
  assert.equal(levelOfCelsius(27.0), 0);
  assert.equal(levelOfCelsius(36.2), 50);
  assert.equal(levelOfCelsius(21.0), -50);
  assert.equal(levelOfCelsius(27.18), 1);
  assert.equal(levelOfCelsius(24.6), -20);
  assert.equal(levelOfCelsius(80), 100);
  assert.equal(levelOfCelsius(-5), -100);
  assert.equal(levelOfCelsius(Number.NaN), 0);
  assert.equal(levelOfFahrenheit(80.6), 0);
  assert.equal(levelOfFahrenheit(97.16), 50);
  assert.equal(levelOfFahrenheit(69.8), -50);
});

test("halves round away from zero, like Rust's round", () => {
  assert.equal(roundHalfAway(0.5), 1);
  assert.equal(roundHalfAway(2.5), 3);
  assert.equal(roundHalfAway(-0.5), -1);
  assert.equal(roundHalfAway(-2.5), -3);
  assert.equal(roundHalfAway(-2.4), -2);
  assert.equal(roundHalfAway(2.4), 2);
  // Never negative zero.
  assert.ok(Object.is(levelOfCelsius(26.99), 0));
});

test("every level round-trips through degrees", () => {
  for (let level = -100; level <= 100; level++) {
    assert.equal(levelOfCelsius(celsiusOf(level)), level);
    assert.equal(levelOfFahrenheit(fahrenheitOf(level)), level);
  }
});

test("degrees show the measured points", () => {
  assert.equal(formatLevel("celsius", 0), "27.0°");
  assert.equal(formatLevel("celsius", 50), "36.0°");
  assert.equal(formatLevel("celsius", -50), "21.0°");
  assert.equal(formatLevel("fahrenheit", 0), "81°");
  assert.equal(formatLevel("fahrenheit", 50), "97°");
  assert.equal(formatLevel("fahrenheit", -50), "70°");
  assert.equal(formatLevel("scale", 50), "+5");
  assert.equal(formatLevel("scale", -50), "−5");
  assert.equal(formatLevel("scale", 0), "0");
});

test("a tap moves one display step each way and stops at the limits", () => {
  for (const unit of ["celsius", "fahrenheit"] as TemperatureUnit[]) {
    for (let level = -95; level <= 95; level++) {
      const up = stepped(unit, level, 1, limits);
      const down = stepped(unit, level, -1, limits);
      assert.ok(up > level, `${unit} ${level} up`);
      assert.ok(down < level, `${unit} ${level} down`);
      assert.equal(unitValue(unit, up), unitValue(unit, level) + unitStep(unit));
      assert.equal(unitValue(unit, down), unitValue(unit, level) - unitStep(unit));
    }
    assert.equal(stepped(unit, 100, 1, limits), 100);
    assert.equal(stepped(unit, -100, -1, limits), -100);
  }
  assert.equal(stepped("scale", 0, 1, limits), 10);
  assert.equal(stepped("scale", 100, 1, limits), 100);
});

test("a tap gesture's amount depends on the direction", () => {
  assert.equal(tapAmount("celsius", 1, true), "1.8 °C");
  assert.equal(tapAmount("celsius", 1, false), "1.2 °C");
  assert.equal(tapAmount("celsius", 5, true), "9.2 °C");
  assert.equal(tapAmount("celsius", 5, false), "6.0 °C");
  assert.equal(tapAmount("fahrenheit", 1, true), "3 °F");
  assert.equal(tapAmount("fahrenheit", 1, false), "2 °F");
  assert.equal(tapAmount("scale", 1, true), "1 point");
  assert.equal(tapAmount("scale", 3, false), "3 points");
});
