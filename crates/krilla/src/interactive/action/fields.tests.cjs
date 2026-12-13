// The Rust test prepends the exact generated helper bodies as functions.
const assert = require("node:assert/strict");
const code = { type: "text", value: "", setFocus() { this.focused = true; } };
const fields = {
  "row.code": code,
  "row.combo": { numItems: 2 },
  "row.list": { numItems: 13 },
  confirmed: { type: "checkbox", required: true, value: "Off" },
  comment: { type: "text", required: true, value: "Off" },
  cost: { type: "text", required: true, value: 0 },
  selection: { type: "listbox", required: true, value: [] },
  output: { required: true, value: "" },
};
const doc = {
  getField(name) { return fields[name] || null; },
  get numFields() { return Object.keys(fields).length; },
  getNthFieldName(i) { return Object.keys(fields)[i]; },
};
const display = { visible: 0, hidden: 1, noPrint: 2, noView: 3 };
function run(name, event = {}, util, special) {
  actions[name].call(doc, event, util, display, special);
  return event;
}

run("focus");
assert.equal(code.focused, true);
delete code.setFocus;
run("focus");
run("tooltip");
assert.equal(code.userName, "A\n€");
run("required");
assert.equal(code.required, true);
run("lock");
assert.equal(code.readonly, true);
run("unlock");
assert.equal(code.readonly, false);
for (const [action, expected] of [["show", 0], ["hide", 1], ["screen", 2], ["print", 3]]) {
  run(action);
  assert.equal(code.display, expected);
}
const report = () => run("missing", { target: { name: "output" } }).value;
assert.equal(report(), "A\n€ • confirmed • selection");
code.value = "OK";
fields.confirmed.value = "Yes";
fields.selection.value = ["value"];
assert.equal(report(), "");

run("single");
run("multi");
assert.equal(fields["row.combo"].currentValueIndices, 0);
assert.deepEqual(fields["row.list"].currentValueIndices, [0, 2, 12]);
fields["row.list"].numItems = 12;
fields["row.list"].currentValueIndices = [1];
run("multi");
assert.deepEqual(fields["row.list"].currentValueIndices, [1]);

// A reader can enumerate export values and indices in different orders.
const options = [["a", "Alpha"], ["a", "Another"], ["z", "Zulu"]];
function labels(indices, values) {
  fields["row.list"] = {
    numItems: options.length, currentValueIndices: indices, value: values,
    getItemAt(i, exported) { return options[i][exported ? 0 : 1]; },
  };
  return run("labels").value;
}
assert.equal(labels([0, 2], ["z", "a"]), "Alpha | Zulu");
assert.equal(labels([0, 1, 2], ["a", "z", "a"]), "Alpha | Another | Zulu");
assert.equal(labels([0, 1], ["z", "a"]), "z | a");
assert.equal(labels(1, "a"), "Another");
assert.equal(labels(-1, "free"), "free");
assert.equal(labels([], []), "");

for (const [i, key] of [..."abcdefghijkl"].entries()) fields[key] = { value: (i + 1) * 10 };
assert.equal(run("twelve").value, "780.00");
fields.a.value = "30";
assert.equal(run("twelve").value, "800.00");
for (const [a, b, expected] of [
  ["0.1", "0.20", "0.30"], [0.1, 0.2, "0.30"], [1, "-1.01", "-0.01"],
  ["  +0001.50 ", "", "1.50"], ["-0.00", null, "0.00"], [" ", 0, "0.00"],
  ["90071992547409.91", "0", "90071992547409.91"],
  ["90071992547409.91", "0.01", ""], ["90071992547409.92", "-1", ""],
  ["1.001", "0", ""], ["1,00", "1", ""], ["1e2", "0", ""], [[], 0, ""],
]) {
  fields.a.value = a;
  fields.b.value = b;
  assert.equal(run("sum").value, expected);
}
delete fields.a;
assert.equal(run("sum").value, "");

const accepted = overrides => run("digits", {
  rc: true, value: "001234", change: "9", selStart: 2, selEnd: 3, ...overrides,
}).rc;
assert.equal(accepted({}), true);
assert.equal(accepted({ selEnd: 2 }), false);
assert.equal(accepted({ change: "07", selEnd: 4 }), true);
assert.equal(accepted({ change: "X" }), false);
assert.equal(accepted({ change: "" }), true);
assert.equal(accepted({ selStart: undefined, change: "123" }), true);
assert.equal(accepted({ willCommit: true, value: "1234567" }), false);
assert.equal(accepted({ willCommit: true, value: "1.00" }), false);
assert.equal(accepted({ willCommit: true, value: "" }), true);
assert.equal(accepted({ rc: false }), false);

// These small stand-ins verify calls and arguments, not viewer implementations.
const util = {
  printx(mask, value) {
    assert.equal(mask, "999-999");
    return value.slice(0, 3) + "-" + value.slice(3);
  },
  scand(mask, value) {
    assert.equal(mask, "yyyy-mm-dd");
    return new Date(value + "T00:00:00Z");
  },
  printd(mask, date) {
    const iso = date.toISOString().slice(0, 10);
    if (mask === "yyyy-mm-dd") return iso;
    assert.equal(mask, "dd.mm.yyyy");
    return iso.split("-").reverse().join(".");
  },
};
assert.equal(run("mask", { value: "001234" }, util).value, "001-234");
assert.equal(run("mask", { value: "001234" }).value, "001234");
let mask;
run("edit", {}, util, value => { mask = value; });
assert.equal(mask, "999-999");
assert.equal(run("date", { value: "2028-02-29" }, util).value, "29.02.2028");
for (const value of ["2025-02-29", "", "invalid"]) {
  assert.equal(run("date", { value }, util).value, value);
}
