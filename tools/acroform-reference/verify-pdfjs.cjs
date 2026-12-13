// Optional behavior check for the trusted Krilla fixtures only.
const { chromium } = require("playwright");
const path = require("node:path");
const assert = require("node:assert/strict");
// Feed the exact committed strings to PDF.js without a native date picker.
// Each row has a field name, accepted inputs and rejected inputs.
const checks = [
  ["iso", ["0001-01-01", "2000-02-29", "2028-02-29", "9999-12-31"],
    ["0000-01-01", "1900-02-29", "2025-02-31", "2026-04-31", "2026-13-01",
     "2026-00-15", "2026-01-00", "2026-1-01", "2026-01-01x", "2026-01-01\n"]],
  ["dmy", ["29.02.2000", "31.12.2026"],
    ["29.02.2100", "31.04.2026", "31/12/2026", "12.31.2026", "01x01x2026"]],
  ["mdy", ["02/29/2024", "12/31/2026"],
    ["02/29/2025", "04/31/2026", "31/12/2026", "12.31.2026"]],
  ["hm", ["00:00", "09:05", "23:59"], ["24:00", "25:61", "09:60", "9:05", "09:05:00"]],
  ["hms", ["00:00:00", "23:59:59"], ["00:00:60", "12:30", "24:00:00", "10:60:09"]],
  ["ampm", ["12:00 am", "12:00 PM", "1:05 pm", "09:15 Am"],
    ["00:30 am", "13:15 pm", "1:60 pm", "11:05", "11:05:00 am"]],
  ["ampms", ["1:05:01 pm", "12:59:59 AM"], ["12:59:60 pm", "11:59 am", "00:00:00 am"]],
];

async function main() {
  const fixtures = ["document_scripts", "funds_request", "calendar_validation"];
  const bundle = path.dirname(require.resolve("pdfjs-dist"));
  const browser = await chromium.launch({
    executablePath: process.env.CHROMIUM,
  });
  try {
    const page = await browser.newPage({ serviceWorkers: "block" });

    await page.route("**/*", (route) => {
      const url = new URL(route.request().url());
      if (url.origin !== "https://krilla.invalid") return route.abort();
      const name = url.pathname.slice(1);
      if (!name)
        return route.fulfill({
          contentType: "text/html",
          body: "<!doctype html>",
        });
      if (["pdf.mjs", "pdf.worker.mjs", "pdf.sandbox.mjs"].includes(name)) {
        return route.fulfill({
          path: path.join(bundle, name),
          contentType: "text/javascript",
        });
      }
      if (fixtures.some(f => name === f + ".pdf"))
        return route.fulfill({
          path: "store/snapshots/" + name,
          contentType: "application/pdf",
        });
      return route.abort();
    });
    await page.goto("https://krilla.invalid/");
    for (const fixture of fixtures) {
      const result = await page.evaluate(async ({ fixture, checks }) => {
        const pdfjs = await import("/pdf.mjs");
        pdfjs.GlobalWorkerOptions.workerSrc = "/pdf.worker.mjs";
        const { QuickJSSandbox } = await import("/pdf.sandbox.mjs");
        const pdf = await pdfjs.getDocument("/" + fixture + ".pdf").promise;
        const objects = await pdf.getFieldObjects();
        const calculationOrder = await pdf.getCalculationOrderIds();
        const actions = await pdf.getJSActions();
        const updates = [];
        const controller = new AbortController();
        window.addEventListener(
          "updatefromsandbox",
          (e) => updates.push(e.detail),
          { signal: controller.signal },
        );
        const sandbox = await QuickJSSandbox();
        sandbox.create({
          objects,
          calculationOrder,
          appInfo: {
            platform: navigator.platform,
            language: navigator.language,
          },
          docInfo: {
            ...(await pdf.getMetadata()).info,
            actions,
            numPages: pdf.numPages,
            URL: "",
            baseURL: "",
            filename: "form.pdf",
          },
        });
        sandbox.dispatchEvent({ id: "doc", name: "Open" });
        const open = updates.splice(0);
        const widget = (name) =>
          objects[name].find((field) => field.type === "text");
        function commit(name, value) {
          sandbox.dispatchEvent({
            id: widget(name).id,
            name: "Keystroke",
            value,
            willCommit: true,
            commitKey: 1,
            selStart: value.length,
            selEnd: value.length,
          });
          return updates.splice(0);
        }
        if (fixture === "calendar_validation") {
          const cases = [];
          for (const [field, valid, invalid] of checks) {
            for (const value of ["", ...valid, ...invalid]) {
              const changes = commit(field, value);
              const update = changes.find(e => e.id === widget(field).id);
              cases.push({ field, value, reject: invalid.includes(value), update });
            }
          }
          controller.abort();
          sandbox.nukeSandbox();
          await pdf.destroy();
          return { version: pdfjs.version, cases };
        }
        const funds = fixture === "funds_request";
        const edit = funds ? commit("cost2", "25.21") : commit("quantity", "3");
        // Feed the reader's post-commit updates into its annotation store.
        for (const { id, value, formattedValue } of edit) {
          if (id && value !== undefined)
            pdf.annotationStorage.setValue(id, {
              value: String(value),
              formattedValue,
            });
        }
        const saved = await pdf.saveDocument();
        const reopened = await pdfjs.getDocument({ data: saved }).promise;
        const fields = await reopened.getFieldObjects();
        const persisted = Object.fromEntries(
          Object.entries(fields).map(([name, list]) => [
            name,
            list.find((f) => f.type === "text").value,
          ]),
        );
        await reopened.destroy();
        let last;
        if (funds) {
          for (const name of ["cost1", "cost2", "own", "third", "balance"])
            last = commit(name, "");
        } else {
          sandbox.dispatchEvent({
            id: widget("quantity").id,
            name: "Keystroke",
            value: "3",
            willCommit: false,
            change: "abc",
            selStart: 0,
            selEnd: 1,
          });
          last = updates.splice(0);
        }
        controller.abort();
        sandbox.nukeSandbox();
        await pdf.destroy();
        const names = Object.fromEntries(
          Object.keys(objects).map((name) => [widget(name).id, name]),
        );
        const values = (events) =>
          Object.fromEntries(events.map((e) => [names[e.id], e.value]));
        return {
          version: pdfjs.version,
          actions: Object.keys(actions),
          open: values(open),
          edit: values(edit),
          persisted,
          last: values(last),
          formatted: edit.find((e) => e.id === widget("total").id)
            ?.formattedValue,
        };
      }, { fixture, checks });
      const { actions, open, edit, persisted, last, formatted } = result;
      if (fixture === "calendar_validation") {
        for (const { field, value, reject, update } of result.cases) {
          const context = field + " " + JSON.stringify(value);
          assert.ok(update, context);
          // A rejected commit requests focus. The reader may clear the old
          // value as well, so do not equate rejection with restoration.
          assert.equal(update.focus === true, reject, context);
          if (!reject) assert.equal(update.value, value, context);
        }
        console.log("Checked", result.cases.length, "calendar and clock commits");
      } else if (fixture === "document_scripts") {
        assert.deepEqual(actions, ["01-double", "02-Gebühr", "OpenAction"]);
        assert.deepEqual(open, { subtotal: 4, total: 5 });
        assert.deepEqual(edit, { quantity: "3", subtotal: 6, total: 7 });
        assert.equal(formatted, "[7]");
        assert.deepEqual(persisted, {
          quantity: "3",
          subtotal: "6",
          total: "7",
        });
        assert.deepEqual(last, { quantity: "3" });
      } else {
        assert.deepEqual(actions, ["helpers", "OpenAction"]);
        assert.deepEqual(open, { total: "125.30", request: "110.00" });
        assert.deepEqual(edit, {
          cost2: "25.21",
          total: "125.31",
          request: "110.01",
        });
        assert.equal(persisted.request, "110.01");
        assert.equal(persisted.total, "125.31");
        assert.equal(persisted.cost2, "25.21");
        assert.equal(last.total, "");
        assert.equal(last.request, "");
      }
      console.log(
        "Verified",
        fixture,
        "with PDF.js",
        result.version,
        "in Chromium",
        browser.version(),
      );
    }
  } finally {
    await browser.close();
  }
}
main().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
