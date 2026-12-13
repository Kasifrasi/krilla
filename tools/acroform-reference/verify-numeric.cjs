// Only use the numeric_actions.pdf produced by the Rust test fixture.
const { firefox } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

async function view(file, enabled, check) {
  const browser = await firefox.launch({
    firefoxUserPrefs: { "pdfjs.disabled": false, "pdfjs.enableScripting": enabled },
  });
  try {
    console.log("Firefox", browser.version(), path.basename(file), { scripting: enabled });
    const page = await browser.newPage();
    page.setDefaultTimeout(10000);
    await page.goto(pathToFileURL(path.resolve(file)).href);
    await page.locator('input[name="left"]').waitFor();
    await check(page);
  } finally {
    await browser.close();
  }
}

async function edit(page, value) {
  const left = page.locator('input[name="left"]');
  await left.click();
  await left.press("ControlOrMeta+a");
  await page.keyboard.type(value);
  await left.press("Tab");
}

async function expectValues(page, expected) {
  const names = ["left", "right", "sum", "product", "mean", "minimum", "maximum"];
  await page.waitForFunction(({ names, expected }) => names.every((name, i) =>
    document.querySelector('.annotationLayer input[name="' + name + '"]')?.value === expected[i]
  ), { names, expected });
  console.log("Verified", expected.join(" | "));
}

async function main() {
  const args = process.argv.slice(2);
  if (args.length > 1 || (args.length && args[0] !== "--check-rejection")) {
    throw new Error("Usage: node tools/acroform-reference/verify-numeric.cjs [--check-rejection]");
  }
  const reject = args.length === 1;
  const output = reject ? "rejected.saved.pdf" : "numeric_actions.saved.pdf";
  const expected = reject ? ["3", "4", "7", "12", "3.5", "3", "4"]
                          : ["5.25", "4", "9.25", "21", "4.625", "4", "5.25"];
  await view("store/snapshots/numeric_actions.pdf", true, async page => {
    await expectValues(page, ["2", "4", "6,00 €", "8", "3", "2", "4"]);
    await edit(page, "3x");
    await expectValues(page, ["3", "4", "7,00 €", "12", "3.5", "3", "4"]);
    if (reject) {
      // Preserve the last accepted input as well as its dependent values.
      const warning = page.waitForEvent("dialog").then(d => d.accept());
      await edit(page, "101");
      await warning;
      await page.waitForFunction(() => document.querySelector('input[name="left"]').value !== "101");
    } else {
      await edit(page, "1");
      await expectValues(page, ["1", "4", "5,00 €", "4", "2.5", "1", "4"]);
      await edit(page, "100");
      await expectValues(page, ["100", "4", "104,00 €", "400", "52", "4", "100"]);
      await edit(page, "5.25");
      await expectValues(page, ["5.25", "4", "9,25 €", "21", "4.625", "4", "5.25"]);
    }
    const bytes = await page.evaluate(async () =>
      Array.from(await window.PDFViewerApplication.pdfDocument.saveDocument()));
    await fs.writeFile(output, Buffer.from(bytes), { flag: "wx" });
  });

  // Use stored values, which can differ from formatted labels.
  await view(output, false, async page => {
    const fields = await page.evaluate(() =>
      window.PDFViewerApplication.pdfDocument.getFieldObjects());
    const names = ["left", "right", "sum", "product", "mean", "minimum", "maximum"];
    const values = names.map(name => fields[name][0].value);
    console.log("Reopened", JSON.stringify(values));
    assert.deepEqual(values, expected);
  });
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
