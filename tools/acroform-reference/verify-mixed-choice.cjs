// Only run on the synthetic Krilla example and grouped test snapshots.
const { firefox } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

const mixed = {
  source: "mixed_choice.pdf",
  input: "qty",
  initial: { qty: "1", amount: "10", rate: "LOW", total: "11" },
  changed: { qty: "3", amount: "30", rate: "HIGH", total: "35" },
};
const groups = ["grouped_choices", "grouped_choices_separate", "grouped_choices_A4"].map(name => ({
  source: path.join("store", "snapshots", name + ".pdf"),
  input: "quantity",
  initial: { quantity: "2", subtotal: "4", "costs.rate": "8", total: "9", "costs.option": "Low" },
  changed: { quantity: "3", subtotal: "6", "costs.rate": "12", total: "13", "costs.option": "High" },
}));

async function withViewer(file, scripting, names, check) {
  const browser = await firefox.launch({
    firefoxUserPrefs: { "pdfjs.disabled": false, "pdfjs.enableScripting": scripting },
  });
  try {
    console.log("Firefox", browser.version(), path.basename(file), { scripting });
    const page = await browser.newPage();
    page.setDefaultTimeout(10000);
    await page.goto(pathToFileURL(path.resolve(file)).href);
    for (const name of names) {
      await page.locator('.annotationLayer [name="' + name + '"]').waitFor({ state: "attached" });
    }
    await check(page);
  } finally {
    await browser.close();
  }
}

async function checkDisplayed(page, expected) {
  const displayed = await page.evaluate(() => Object.fromEntries(
    Array.from(document.querySelectorAll(".annotationLayer [name]"), (el) => [el.name, el.value])
  ));
  assert.deepEqual(displayed, expected, "displayed values: " + JSON.stringify(displayed));
}

async function editAndSave(file, {source, input, initial, changed}) {
  await withViewer(source, true, Object.keys(initial), async (page) => {
    if (input === "qty") {
      await checkDisplayed(page, initial);
    } else {
      // The combo's free initial value is outside /Opt. Report the native
      // control separately so the calculation can still be tested.
      const fields = await page.evaluate(() => window.PDFViewerApplication.pdfDocument.getFieldObjects());
      const raw = fields["costs.rate"].find(item => item.value !== undefined)?.value;
      assert.deepEqual(Array.isArray(raw) ? raw : [raw], [initial["costs.rate"]]);
      const shown = await page.locator('[name="costs.rate"]').inputValue();
      console.log("Free initial value", JSON.stringify({ raw, shown }));
    }
    const qty = page.locator('input[name="' + input + '"]');
    await qty.click();
    await qty.press("ControlOrMeta+a");
    await page.keyboard.type(changed[input]);
    await qty.press("Tab");
    // A single commit must update the entire chain. No second edit or explicit recalculation.
    try {
      await page.waitForFunction((values) => Object.entries(values).every(([name, value]) =>
        document.querySelector('.annotationLayer [name="' + name + '"]')?.value === value
      ), changed);
    } catch (error) {
      await checkDisplayed(page, changed);
      throw error;
    }
    const bytes = await page.evaluate(async () =>
      Array.from(await window.PDFViewerApplication.pdfDocument.saveDocument()));
    await fs.writeFile(file, Buffer.from(bytes), { flag: "wx" });
    console.log("Calculation order and live values OK");
  });
}

async function checkSaved(file, changed) {
  // Disable scripts in a fresh process so reopening cannot silently fix stale values.
  await withViewer(file, false, Object.keys(changed), async (page) => {
    await checkDisplayed(page, changed);
    const fields = await page.evaluate(() =>
      window.PDFViewerApplication.pdfDocument.getFieldObjects());
    for (const [name, expected] of Object.entries(changed)) {
      const value = fields[name].find(item => item.value !== undefined)?.value;
      // PDF.js can represent selected options as a list even for single selection.
      assert.deepEqual(Array.isArray(value) ? value : [value], [expected], name + " stored value");
    }
    console.log("Stored and displayed values after reopen OK");
  });
}

async function main() {
  const args = process.argv.slice(2);
  if (args.some(arg => !["--keep-saved", "--grouped"].includes(arg))) {
    throw new Error("Usage: node tools/acroform-reference/verify-mixed-choice.cjs [--keep-saved] [--grouped]");
  }
  const keep = args.includes("--keep-saved");
  const dir = await fs.mkdtemp(path.join(keep ? process.cwd() : os.tmpdir(), "krilla-mixed-"));
  try {
    for (const fixture of args.includes("--grouped") ? groups : [mixed]) {
      const file = path.join(dir, path.basename(fixture.source, ".pdf") + ".saved.pdf");
      await editAndSave(file, fixture);
      if (keep) console.log("Saved copy for independent checks:", file);
      await checkSaved(file, fixture.changed);
    }
  } finally {
    if (!keep) await fs.rm(dir, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
