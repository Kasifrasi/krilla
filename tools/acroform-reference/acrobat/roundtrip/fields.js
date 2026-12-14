// Acrobat Pro console. Select this entire file and run once on a fresh
// two-page US Letter document. Discard the document if setup fails.
function fields(doc, check) {
    if (Number(doc.numPages) !== 2 || Number(doc.numFields) !== 0) {
        throw new Error("Open an empty two-page test document first.");
    }

    // Independent terminal fields with the same partial name. One of them
    // has two widgets. The numeric suffixes address widgets in Acrobat JS.
    doc.addField("kunde.name", "text", 0, [48, 740, 284, 712]);
    doc.addField("kunde.name", "text", 1, [48, 740, 284, 712]);
    var delivery = doc.addField("lieferung.name", "text", 0, [48, 696, 284, 668]);
    delivery.value = "Depot";
    var customer = doc.getField("kunde.name");
    customer.defaultValue = "Ada";
    customer.value = "Lin";
    check("TREE-01.page0", doc.getField("kunde.name.0").value, "Lin");
    check("TREE-01.page1", doc.getField("kunde.name.1").value, "Lin");
    check("TREE-01.independent", delivery.value, "Depot");
    doc.resetForm(["kunde.name"]);
    check("TREE-01.reset0", doc.getField("kunde.name.0").value, "Ada");
    check("TREE-01.reset1", doc.getField("kunde.name.1").value, "Ada");
    check("TREE-01.excluded", delivery.value, "Depot");

    var box = doc.addField("consent", "checkbox", 0, [48, 650, 68, 630]);
    box.checkThisBox(0, false);
    check("BUTTON-01.off", box.value, "Off");
    box.checkThisBox(0, true);
    check("BUTTON-01.checked", Boolean(box.isBoxChecked(0)), true);
    check("BUTTON-01.export", String(box.value) !== "Off", true);
    box.checkThisBox(0, false);
    check("BUTTON-01.cleared", Boolean(box.isBoxChecked(0)), false);
    check("BUTTON-01.final", box.value, "Off");

    // insertItemAt uses individual strings, independent of array marshalling.
    var country = doc.addField("country", "combobox", 0, [48, 610, 284, 582]);
    country.insertItemAt("Deutschland", "DE", 0);
    country.insertItemAt("Spanien", "ES", 1);
    country.currentValueIndices = 1;
    check("CHOICE-01.label", country.getItemAt(1, false), "Spanien");
    check("CHOICE-01.export", country.value, "ES");
    country.value = "DE";
    check("CHOICE-01.index", country.currentValueIndices, 0);
    check("CHOICE-01.display", country.getItemAt(0, false), "Deutschland");
    check("CHOICE-01.value", country.value, "DE");

    // SG25 positive fixture. Krilla tests cover invalid multiple placements.
    var signature = doc.addField("approval", "signature", 1, [48, 660, 300, 590]);
    check("SIG-01.type", signature.type, "signature");
    check("SIG-01.page", signature.page, 1);
    check("SIG-01.terminalCount", doc.numFields, 5);
}

fields(this, function(id,a,b){console.println(id+" "+(String(a)===String(b)?"PASS":"FAIL")+" actual="+a+" expected="+b);});
