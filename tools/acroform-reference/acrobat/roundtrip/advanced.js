// Acrobat Pro console. Run on a fresh two-page US Letter document.
function advanced(doc, check) {
    if (Number(doc.numPages) !== 2 || Number(doc.numFields) !== 0) {
        throw new Error("Open an empty two-page test document first.");
    }

    // Effective values corresponding to the Rust nested_text_and_document_defaults
    // case. Acrobat can materialize properties on leaves. This does not test the
    // physical placement of inherited keys in the Krilla file.
    var name = "order.section.first";
    doc.addField(name, "text", 0, [48, 740, 284, 712]);
    doc.addField(name, "text", 1, [48, 740, 284, 712]);
    var first = doc.getField(name);
    var second = doc.addField("order.section.second", "text", 0, [48, 700, 284, 672]);
    var outside = doc.addField("order.outer", "text", 0, [48, 660, 284, 632]);
    outside.defaultValue = "parent";
    outside.value = "shared";
    outside.readonly = true;
    first.required = true;
    first.charLimit = 6;
    first.defaultValue = "child";
    first.value = "shared";
    second.charLimit = 5;
    second.defaultValue = "child";
    second.value = "local";
    check("TREE-01.leaves", doc.getField("order.section").getArray().length, 2);
    check("INHERIT-01.first", first.value, "shared");
    check("INHERIT-01.second", second.value, "local");
    check("INHERIT-01.required", first.required, true);
    check("INHERIT-01.editable", first.readonly, false);
    check("INHERIT-01.optional", second.required, false);
    check("INHERIT-01.outer", outside.readonly, true);
    doc.getField(name + ".1").value = "new";
    check("TREE-01.sibling", doc.getField(name + ".0").value, "new");
    doc.resetForm(["order.section"]);
    check("TREE-01.groupFirst", first.value, "child");
    check("TREE-01.groupSecond", second.value, "child");
    check("TREE-01.outside", outside.value, "shared");

    // Three widgets with two equal export names on different pages.
    function radio(key, y, sync) {
        doc.addField(key, "radiobutton", 0, [48, y, 68, y - 20]);
        doc.addField(key, "radiobutton", 1, [48, y, 68, y - 20]);
        doc.addField(key, "radiobutton", 0, [88, y, 108, y - 20]);
        var r = doc.getField(key);
        r.exportValues = ["A", "A", "B"];
        r.radiosInUnison = sync;
        var id = "BUTTON-01." + key + ".";
        r.checkThisBox(2, true);
        check(id + "other", r.value, "B");
        r.checkThisBox(1, true);
        check(id + "export", r.value, "A");
        check(id + "first", Boolean(r.isBoxChecked(0)), sync);
        check(id + "second", Boolean(r.isBoxChecked(1)), true);
        check(id + "third", Boolean(r.isBoxChecked(2)), false);
    }
    radio("single", 600, false);
    radio("together", 560, true);

    var list = doc.addField("languages", "listbox", 0, [48, 510, 250, 400]);
    list.setItems([["English", "en"], ["Deutsch", "de"], ["Espanol", "es"]]);
    list.multipleSelection = true;
    list.currentValueIndices = [1, 2];
    check("CHOICE-01.indices", list.currentValueIndices.join(","), "1,2");
    check("CHOICE-01.values", list.value.join(","), "de,es");
    check("CHOICE-01.label1", list.getItemAt(1, false), "Deutsch");
    check("CHOICE-01.label2", list.getItemAt(2, false), "Espanol");
    var free = doc.addField("quantity", "combobox", 0, [48, 380, 250, 350]);
    free.setItems(["4", "12"]);
    free.editable = true;
    free.commitOnSelChange = false;
    free.currentValueIndices = 1;
    check("CHOICE-02.selected", free.value, "12");
    free.value = "8";
    check("CHOICE-02.free", free.value, "8");
    check("CHOICE-02.index", free.currentValueIndices, -1);
    check("CHOICE-02.options", free.numItems, 2);
    var same = doc.addField("duplicate", "listbox", 0, [48, 330, 250, 250]);
    same.setItems([["Home", "DE"], ["Office", "DE"], ["Other", "GB"]]);
    same.commitOnSelChange = true;
    same.currentValueIndices = 1;
    check("CHOICE-02.duplicateIndex", same.currentValueIndices, 1);
    check("CHOICE-02.duplicateLabel", same.getItemAt(1, false), "Office");
    check("CHOICE-02.duplicateValue", same.value, "DE");
    check("CHOICE-02.immediate", same.commitOnSelChange, true);
    check("CHOICE-02.deferred", free.commitOnSelChange, false);

    // Unsigned field only. Preserve digest preferences and a scoped lock.
    var sig = doc.addField("approval", "signature", 1, [48, 470, 300, 400]);
    check("SIG-01.page", sig.page, 1);
    check("SIG-01.type", sig.type, "signature");
}

// Console only. Acrobat denies setLock in document scripts. Do not change
// security preferences. Save this version separately and run CheckAdvanced
// with the optional --seed argument to check both dictionaries on disk.
function advancedSeed(doc, check) {
    var name = "order.section.first";
    var sig = doc.getField("approval");
    sig.setLock({action:"Include", fields:[name, "quantity"]});
    check("SIG-02.action", sig.getLock().action, "Include");
    check("SIG-02.fields", sig.getLock().fields.join(","), name + ",quantity");
    sig.signatureSetSeedValue({digestMethod:["SHA256"], reasons:["Reviewed"]});
    check("SIG-02.digest", sig.signatureGetSeedValue().digestMethod[0], "SHA256");
    check("SIG-02.reason", sig.signatureGetSeedValue().reasons[0], "Reviewed");
}

function advancedReport(id, a, b) {
    console.println(id+" "+(String(a)===String(b)?"PASS":"FAIL")+" actual="+a+" expected="+b);
}
advanced(this, advancedReport);
advancedSeed(this, advancedReport);
