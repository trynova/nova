// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

function assertEquals(actual, expected, message) {
  if (actual !== expected) {
    throw new Error(`${message}: expected ${expected}, got ${actual}`);
  }
}

function breakOrReturn(x) {
  a: {
    if (x) break a;
    return "returned";
  }
  return "after";
}
assertEquals(breakOrReturn(true), "after", "break before return");
assertEquals(breakOrReturn(false), "returned", "return in block");

function breakFromLoop(node) {
  a: {
    while (node !== null) {
      if (node.host) break a;
      node = node.parent;
    }
    throw new Error("no host");
  }
  return node.host;
}
assertEquals(
  breakFromLoop({ host: 0, parent: { host: 1 } }),
  1,
  "break from loop before throw",
);

function nested(x) {
  let log = "";
  a: {
    b: {
      if (x) break b;
      break a;
    }
    log += "b";
    break a;
  }
  return log + "a";
}
assertEquals(nested(true), "ba", "break to inner label");
assertEquals(nested(false), "a", "break to outer label");
assertEquals((0, eval)("a: { 1; break a }"), 1, "completion value");
assertEquals((0, eval)("3; a: { break a }"), 3, "empty completion value");
