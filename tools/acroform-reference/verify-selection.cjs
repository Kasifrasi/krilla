// Run only against the synthetic Krilla selection fixtures, never arbitrary PDFs.
const { firefox } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const os = require("node:os");
const { pathToFileURL } = require("node:url");

async function view(file, scripting, check) {
  const browser = await firefox.launch({
    firefoxUserPrefs: { "pdfjs.disabled": false, "pdfjs.enableScripting": scripting },
  });
  try {
    console.log("Firefox", browser.version(), path.basename(file), { scripting });
    const page = await browser.newPage();
    page.setDefaultTimeout(10000);
    await page.goto(pathToFileURL(path.resolve(file)).href);
    await page.locator('input[name="indices"]').waitFor({ state: "attached" });
    if (scripting) await page.waitForFunction(() => window.PDFViewerApplication.pdfScriptingManager.ready);
    await check(page);
  } finally {
    await browser.close();
  }
}

async function values(page) {
  return page.evaluate(() => Array.from(
    document.querySelectorAll(".annotationLayer [name]"),
    el => [el.name, el.options ? Array.from(el.selectedOptions, opt => opt.value) : el.value]
  ).reduce((fields, [name, value]) => ({ ...fields, [name]: value }), {}));
}

const initial = {
  code: "AB12", "route.origin": ["de"], "route.stops": ["fr", "es"],
  start: "Germany", end: "France, Spain", indices: "1 | 0,2",
};
const saved = {
  code: "DEX", "route.origin": ["es"], "route.stops": ["de", "es"],
  start: "Spain", end: "Germany, Spain", indices: "2 | 1,2",
};

async function edit(source, output, checkInitial) {
  await view(source, true, async page => {
    assert.deepEqual(await values(page), initial);
    // Observe the viewer's actual event payloads, including its commit flag.
    await page.evaluate(() => {
      window.selectionEvents = [];
      window.PDFViewerApplication.eventBus.on("dispatcheventinsandbox", ({ detail }) => {
        if (detail?.name === "Keystroke") window.selectionEvents.push(detail);
      });
    });
    const origin = page.locator('select[name="route.origin"]');
    const stops = page.locator('select[name="route.stops"]');
    const code = page.locator('input[name="code"]');
    async function expect(name, value) {
      await page.waitForFunction(([n, v]) =>
        document.querySelector('.annotationLayer input[name="' + n + '"]')?.value === v,
        [name, value]);
    }
    if (checkInitial) {
      // Changing only the origin must not silently reduce the list selection.
      await origin.selectOption("es");
      await expect("start", "Spain");
      assert.deepEqual(await values(page), {
        ...initial, "route.origin": ["es"], start: "Spain", indices: "2 | 0,2",
      });
      return;
    }
    for (const [exports, labels, indices] of [
      [["de", "es"], "Germany, Spain", "1 | 1,2"],
      [["fr"], "France", "1 | 0"],
      [[], "", "1 | "],
      [["de", "es"], "Germany, Spain", "1 | 1,2"],
    ]) {
      await stops.selectOption(exports);
      await expect("indices", indices);
      await expect("end", labels);
    }
    await origin.selectOption("es");
    await expect("indices", saved.indices);
    await code.click();
    await code.press("ControlOrMeta+a");
    await page.keyboard.type("dEx");
    await expect("code", "DEX");
    await code.press("Tab");
    await page.waitForFunction(() => window.selectionEvents.some(e => e.willCommit));
    const events = await page.evaluate(() => window.selectionEvents);
    const choices = events.filter(e => !e.willCommit && e.changeEx != null);
    assert.deepEqual(choices.map(e => [e.change, e.changeEx]), [
      [["Germany", "Spain"], ["de", "es"]],
      [["France"], ["fr"]],
      [[], []],
      [["Germany", "Spain"], ["de", "es"]],
      ["Spain", "es"],
    ]);
    assert.ok(events.some(e => e.change === "d" && e.changeEx == null));
    assert.ok(events.some(e => e.willCommit && e.value === "DEX"));
    assert.deepEqual(await values(page), saved);
    const bytes = await page.evaluate(async () =>
      Array.from(await window.PDFViewerApplication.pdfDocument.saveDocument()));
    await fs.writeFile(output, Buffer.from(bytes), { flag: "wx" });
  });
}

async function main() {
  const args = process.argv.slice(2);
  if (args.some(arg => !["--keep-saved", "--check-initial"].includes(arg))) {
    throw new Error("Usage: node verify-selection.cjs [--keep-saved] [--check-initial]");
  }
  const checkInitial = args.includes("--check-initial");
  const keep = args.includes("--keep-saved") && !checkInitial;
  const dir = await fs.mkdtemp(path.join(keep ? process.cwd() : os.tmpdir(), "krilla-selection-"));
  try {
    for (const name of ["selection", "selection_separate"]) {
      const file = path.join(dir, name + ".saved.pdf");
      await edit(path.join("store", "snapshots", name + ".pdf"), file, checkInitial);
      if (checkInitial) continue;
      if (keep) console.log("Saved copy for independent checks:", file);
      await view(file, false, async page => {
        assert.deepEqual(await values(page), saved);
        // Page annotations retain the entire selection even in readers that
        // expose only the first value through getFieldObjects().
        const stored = await page.evaluate(async () => {
          const page = await window.PDFViewerApplication.pdfDocument.getPage(1);
          const annotations = await page.getAnnotations();
          return Object.fromEntries(annotations.map(a => [a.fieldName, a.fieldValue]));
        });
        assert.deepEqual(stored, saved);
      });
    }
  } finally {
    if (!keep) await fs.rm(dir, { recursive: true, force: true });
  }
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
