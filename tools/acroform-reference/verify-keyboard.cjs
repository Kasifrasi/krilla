// Run only against locally generated synthetic fixtures. See ACCESSIBILITY.md.
const assert = require("node:assert/strict");
const { join } = require("node:path");
const { pathToFileURL } = require("node:url");
const { firefox } = require("playwright");

const controls = ".annotationLayer input, .annotationLayer select";

async function traverse(page, order, key) {
  // A page container can itself receive focus at the page boundary.
  let index = 0;
  for (let step = 0; index < order.length && step < order.length + 4; step++) {
    await page.keyboard.press(key);
    const id = await page.evaluate(() => document.activeElement.dataset.elementId);
    if (id) assert.equal(id, order[index++], key + " reached unexpected widget");
  }
  assert.equal(index, order.length, key + " did not reach all widgets");
}

async function check(browser, path, expected, labels) {
  const page = await browser.newPage({ viewport: { width: 1250, height: 2700 } });
  page.setDefaultTimeout(15000);
  try {
    await page.goto(pathToFileURL(path).href);
    const widgets = page.locator(controls).filter({ visible: true });
    await widgets.nth(expected.length - 1).waitFor();
    const entries = await widgets.evaluateAll(items => items.filter(el => !el.disabled).map(el => ({
      name: el.name,
      page: Number(el.closest(".page").dataset.pageNumber),
      id: el.dataset.elementId,
    })));
    assert.deepEqual(entries.map(({ page, name }) => [page, name]), expected);
    const ids = entries.map(({ id }) => id);
    assert.equal(new Set(ids).size, expected.length);
    assert.ok(ids.every(Boolean));
    await widgets.first().focus();
    assert.equal(await page.evaluate(() => document.activeElement.dataset.elementId), ids[0]);
    await traverse(page, ids.slice(1), "Tab");
    await traverse(page, ids.slice(0, -1).reverse(), "Shift+Tab");
    console.log(path, ids.length, ids.length === 1 ? "widget focused" : "widgets, forward and reverse order OK");

    // Report names independently of navigation. An empty name is a finding,
    // never an expected result that a later viewer must reproduce.
    for (const [role, label] of labels) {
      const layer = page.locator(".annotationLayer");
      const count = await layer.getByRole(role).count();
      const named = await layer.getByRole(role, { name: label, exact: true }).count();
      const empty = await layer.getByRole(role, { name: "", exact: true }).count();
      console.log(" ", role, JSON.stringify(label), named + "/" + count, "match,", empty, "unnamed");
    }
  } finally {
    await page.close();
  }
}

async function run(snapshots, examples, mode) {
  if (!snapshots) throw Error("Pass the Krilla snapshots directory and optionally the Typst PDF directory");
  const browser = await firefox.launch({
    // Leave time for speech between keystrokes on a desktop with Orca.
    headless: mode !== "--headed",
    slowMo: mode === "--headed" ? 1500 : 0,
    firefoxUserPrefs: { "pdfjs.disabled": false, "pdfjs.enableScripting": false },
  });
  try {
    console.log("Firefox", browser.version(), "PDF scripting disabled");
    await check(browser, join(snapshots, "automatic_UA1.pdf"),
      [[1, "amount"]], [["textbox", "Amount"]]);
    await check(browser, join(snapshots, "repeated_UA1.pdf"),
      [[1, "currency"], [2, "currency"]], [["textbox", "Currency"]]);
    await check(browser, join(snapshots, "alt_widgets_UA1.pdf"),
      [[1, "agree"], [2, "agree"]], [["checkbox", "I agree"], ["region", "I agree"]]);

    if (examples) {
      const order = [];
      for (let i = 1; i <= 12; i++) {
        const page = i <= 6 ? 1 : 2;
        order.push([page, "q" + i], [page, "currency"]);
      }
      order.push([2, "currency"]);
      for (const [lang, qty, unit] of [
        ["de", "Menge", "Währung"], ["en", "Quantity", "Currency"],
        ["es", "Cantidad", "Moneda"], ["fr", "Quantité", "Devise"],
        ["pt", "Quantidade", "Moeda"],
      ]) {
        await check(browser, join(examples, "example-" + lang + ".pdf"),
          order, [["textbox", qty], ["combobox", unit]]);
      }
    }
  } finally {
    await browser.close();
  }
}

run(...process.argv.slice(2)).catch(error => {
  console.error(error);
  process.exitCode = 1;
});
