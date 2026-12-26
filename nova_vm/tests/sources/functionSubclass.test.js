// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

function assertEquals(actual, expected, message) {
  if (actual !== expected) {
    throw new Error(`${message}: expected ${expected}, got ${actual}`);
  }
}

function assertOwnReadonly(object, key, value, message) {
  const desc = Object.getOwnPropertyDescriptor(object, key);
  assertEquals(typeof desc, "object", `${message} has own ${key}`);
  assertEquals(desc.value, value, `${message} ${key} value`);
  assertEquals(desc.writable, false, `${message} ${key} writable`);
  assertEquals(desc.enumerable, false, `${message} ${key} enumerable`);
  assertEquals(desc.configurable, true, `${message} ${key} configurable`);
}

// Functions with a non-default prototype get their backing object at creation.
class Fn extends Function {}
const fn = new Fn("a", "b", "return a + b");
assertOwnReadonly(fn, "length", 2, "Function subclass instance");
assertOwnReadonly(fn, "name", "anonymous", "Function subclass instance");
assertEquals(fn(1, 2), 3, "Function subclass call");
assertEquals(
  Object.getOwnPropertyNames(fn).join(),
  "length,name,prototype",
  "Function subclass own keys",
);

const GeneratorFunction = Object.getPrototypeOf(function* () {}).constructor;
class GFn extends GeneratorFunction {}
const gfn = new GFn("a", "yield a");
assertOwnReadonly(gfn, "length", 1, "GeneratorFunction subclass instance");
assertOwnReadonly(gfn, "name", "anonymous", "GeneratorFunction subclass instance");

class Base {}
class Derived extends Base {
  constructor(a, b) {
    super();
  }
}
assertOwnReadonly(Derived, "length", 2, "derived class");
assertOwnReadonly(Derived, "name", "Derived", "derived class");

class StaticName extends Base {
  constructor() {
    super();
  }
  static name() {
    return "static";
  }
}
assertEquals(StaticName.name(), "static", "static name method");

assertEquals(delete fn.length, true, "delete length");
assertEquals(Object.hasOwn(fn, "length"), false, "length deleted");
