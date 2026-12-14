// Acrobat Pro console. Select this entire file and run it once on a new,
// blank two-page US Letter document with automatic calculations enabled.
// Save the result as a new PDF for the independent appearance checks.
function currency(doc, check) {
    if (doc.numPages != 2 || doc.numFields != 0) {
        throw new Error("Expected two empty pages with no form fields.");
    }

    function add(name, type, page, x, top) {
        return doc.addField(name, type, page, [x, top, x + 110, top - 26]);
    }
    function calculated(name, expression) {
        var field = doc.getField(name);
        field.readonly = true;
        field.setAction("Calculate", "event.value = " + expression + ";");
    }
    function value(name) {
        return doc.getField(name).value;
    }
    function mixed(q, expected) {
        doc.getField("qty").value = q;
        var state = [value("qty"), value("amount"), value("rate"), value("total")];
        check("CALC-01.qty-" + q, state.join("/"), expected);
    }

    // Field creation order deliberately differs from the calculation order.
    add("total", "text", 0, 444, 740);
    var rate = add("rate", "combobox", 0, 312, 740);
    rate.setItems(["LOW", "HIGH"]);
    rate.editable = true;
    add("amount", "text", 0, 180, 740);
    add("qty", "text", 0, 48, 740);
    calculated("amount", "Number(this.getField('qty').value) * 10");
    calculated("rate", "Number(this.getField('amount').value) >= 20 ? 'HIGH' : 'LOW'");
    calculated("total", "Number(this.getField('amount').value) + (this.getField('rate').value === 'HIGH' ? 5 : 1)");
    mixed(1, "1/10/LOW/11");
    mixed(2, "2/20/HIGH/25");
    mixed(0, "0/0/LOW/1");
    mixed(3, "3/30/HIGH/35");

    // One shared currency field with six widgets on page one and seven on page two.
    var terms = [];
    var i, page, top;
    add("sum", "text", 1, 252, 240);
    for (i = 1; i <= 12; i++) {
        page = i <= 6 ? 0 : 1;
        top = 660 - ((i - 1) % 6) * 70;
        add("q" + i, "text", page, 72, top);
        add("line" + i, "text", page, 252, top);
        add("currency", "combobox", page, 432, top);
        terms.push("Number(this.getField('line" + i + "').value)");
    }
    add("currency", "combobox", 1, 432, 240);
    var selector = doc.getField("currency");
    selector.setItems(["EUR", "MZN"]);
    selector.editable = true;
    selector.defaultValue = "EUR";
    selector.value = "EUR";
    for (i = 1; i <= 12; i++) {
        calculated("line" + i, "Number(this.getField('q" + i + "').value) * " + (i * 10));
    }
    calculated("sum", terms.join(" + "));
    for (i = 1; i <= 12; i++) {
        doc.getField("q" + i).value = 1;
    }
    check("AP-01.initial-currency", value("currency"), "EUR");
    check("AP-01.initial-sum", value("sum"), 780);
    selector.value = "MZN";
    check("AP-01.no-conversion", value("sum"), 780);
    doc.getField("q1").value = 3;
    check("AP-01.final-currency", value("currency"), "MZN");
    check("AP-01.final-line1", value("line1"), 30);
    check("AP-01.final-sum", value("sum"), 800);
    check("CALC-01.independent", value("total"), 35);
}
currency(this, function(id, a, b) { console.println(id + " " + (String(a) === String(b) ? "PASS" : "FAIL") + " actual=" + a + " expected=" + b); });
