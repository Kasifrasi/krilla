// Exercise only the two synthetic reset_controls fixtures from the Rust tests.
const { firefox } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

async function view(file, scripting, check) {
  const browser = await firefox.launch({
    firefoxUserPrefs: { "pdfjs.disabled": false, "pdfjs.enableScripting": scripting },
  });
  try {
    const page = await browser.newPage();
    page.setDefaultTimeout(15000);
    await page.goto(pathToFileURL(path.resolve(file)).href);
    await page.locator('input[name="rows.a"]').nth(1).waitFor();
    console.log("Firefox", browser.version(), file, { scripting });
    await check(page);
  } finally {
    await browser.close();
  }
}

async function expectFields(page, a, b, fee, total) {
  await page.waitForFunction(({ a, b, fee, total }) => {
    const values = name => [...document.querySelectorAll('input[name="' + name + '"]')]
      .map(e => e.value);
    const copies = values("rows.a");
    const result = values("total")[0];
    return copies.length === 2 && copies.every(value => value === a) &&
      values("rows.b")[0] === b && values("fee")[0] === fee &&
      values("copy")[0] === a && (result === total || result === total + ".00");
  }, { a, b, fee, total });
  console.log("Rows and fee", a, b, fee, "total label", await page.locator('input[name="total"]').inputValue());
}

async function run(name, dir) {
  const file = path.join(dir, name + ".saved.pdf");
  await view(path.join("store", "snapshots", name + ".pdf"), true, async page => {
    await expectFields(page, "5", "7", "11", "23");
    const links = page.locator(".pushButton a");
    assert.equal(await links.count(), 5);
    const input = page.locator('input[name="rows.a"]').nth(1);
    await input.click();
    await input.press("ControlOrMeta+a");
    await page.keyboard.type("9");
    await input.press("Tab");
    await expectFields(page, "9", "7", "11", "27");
    const total = page.locator('input[name="total"]');
    assert.equal(await total.inputValue(), "27.00");

    // An explicit calculation produces the same result. Observe the actual
    // calculation update so a button which does nothing cannot pass.
    await total.evaluate(el => {
      window.calculationUpdates = [];
      el.addEventListener("updatefromsandbox", e => {
        if (e.detail.value !== undefined) window.calculationUpdates.push(e.detail);
      });
    });
    await links.nth(2).click();
    await page.waitForFunction(() => window.calculationUpdates.some(e => Number(e.value) === 27));
    await links.nth(0).click();
    await expectFields(page, "2", "3", "11", "16");
    await links.nth(1).click();
    await expectFields(page, "2", "3", "1", "6");

    for (const [i, expected] of [[3, "Field check"], [4, "Input check"]]) {
      const shown = page.waitForEvent("dialog").then(async dialog => {
        const message = dialog.message();
        await dialog.accept();
        return message;
      });
      const [message] = await Promise.all([shown, links.nth(i).click()]);
      assert.equal(message, expected);
    }
    const bytes = await page.evaluate(async () =>
      Array.from(await PDFViewerApplication.pdfDocument.saveDocument()));
    await fs.writeFile(file, Buffer.from(bytes), { flag: "wx" });
  });

  await view(file, false, async page => {
    await expectFields(page, "2", "3", "1", "6");
    const fields = await page.evaluate(() => PDFViewerApplication.pdfDocument.getFieldObjects());
    for (const [key, expected] of Object.entries({
      "rows.a": "2", "rows.b": "3", fee: "1", copy: "2", total: "6",
    })) {
      const widgets = fields[key].filter(field => field.type === "text");
      assert.equal(widgets.length, key === "rows.a" ? 2 : 1);
      for (const widget of widgets) assert.equal(widget.value, expected, key);
    }
  });
}

async function main() {
  const keep = process.argv.includes("--keep-saved");
  const dir = await fs.mkdtemp(path.join(keep ? process.cwd() : os.tmpdir(), "krilla-reset-"));
  try {
    for (const name of ["reset_controls", "reset_controls_separate"]) await run(name, dir);
  } finally {
    if (!keep) await fs.rm(dir, { recursive: true, force: true });
  }
}
main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
