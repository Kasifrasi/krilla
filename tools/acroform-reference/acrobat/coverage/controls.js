// Independent Acrobat examples. Only use the two-page synthetic inputs.
function controls(doc, check, edition) {
    var next = 0;
    function add(name, type, page) {
        var col = Math.floor(next / 12), y = 755 - (next++ % 12) * 57, x = 25 + 180 * col;
        return doc.addField(name, type, page || 0, [x, y, x + 150, y - 35]);
    }
    attempt("families", function() {
        check("push", add("press", "button").type, "button");
        check("signature", add("sign", "signature").type, "signature");
        var c = add("active", "checkbox");
        check("checkbox", c.type, "checkbox");
        c.checkThisBox(0, true);
        check("on", Boolean(c.isBoxChecked(0)), true);
        check("on-export", c.value, c.exportValues[0]);
        c.checkThisBox(0, false);
        check("off", c.value, "Off");
        c.checkThisBox(0, true);
        var c2 = add("copy", "checkbox");
        add("copy", "checkbox", 1);
        c2 = doc.getField("copy");
        c2.checkThisBox(0, true);
        check("copy-on", Boolean(c2.isBoxChecked(1)), true);
        c2.checkThisBox(1, false);
        check("copy-off", Boolean(c2.isBoxChecked(0)), false);
    });
    function radio(name, together) {
        add(name, "radiobutton");
        add(name, "radiobutton", 1);
        add(name, "radiobutton");
        var r = doc.getField(name);
        check(name + "-type", r.type, "radiobutton");
        r.exportValues = ["same", "same", "Gr\u00fc\u00dfe"];
        r.radiosInUnison = together;
        r.checkThisBox(2, true);
        check(name + "-unicode", r.value, "Gr\u00fc\u00dfe");
        r.checkThisBox(1, true);
        check(name + "-second", Boolean(r.isBoxChecked(1)), true);
        check(name + "-first", Boolean(r.isBoxChecked(0)), together);
        check(name + "-last", Boolean(r.isBoxChecked(2)), false);
        check(name + "-export", r.value, "same");
    }
    attempt("radio", function(){radio("single", false);});
    attempt("unison", function(){radio("together", true);});
    attempt("inherited", function() {
        var f = doc.getField("owner.inherited");
        check("inherit-export", f.exportValues[0], "Mail");
    });
    attempt("plain", function() {
        var f = add("plain", "text");
        check("tx", f.type, "text");
        check("one-line", f.multiline, false);
        f.textSize = 11;
        f.value = "ABC";
        check("plain-size", f.textSize, 11);
        f.doNotSpellCheck = true;
        check("spell", f.doNotSpellCheck, true);
        f.doNotScroll = true;
        check("no-scroll", f.doNotScroll, true);
        var m = add("multiple", "text");
        m.multiline = true;
        m.value = "A\rB";
        check("newline", /A[\r\n]+B/.test(m.value), true);
        check("scroll", m.doNotScroll, false);
    });
    attempt("password", function() {
        var f = add("secret", "text");
        f.password = true;
        check("password", f.password, true);
        check("empty-password", f.value, "");
    });
    attempt("file", function() {
        var f = doc.getField("upload");
        check("file", f.fileSelect, true);
    });
    attempt("comb", function() {
        var f = add("cells", "text");
        check("no-limit", f.charLimit, 0);
        f.charLimit = 4;
        f.comb = true;
        f.value = "ABCD";
        check("comb", f.comb, true);
        check("comb-limit", f.charLimit, 4);
        check("comb-text", f.value, "ABCD");
    });
    attempt("rich", function() {
        var f = add("rich", "text");
        f.richText = true;
        f.richValue = [{text:"Note",fontWeight:700}];
        check("rich-plain", f.value, "Note");
        check("rich-bold", f.richValue[0].fontWeight, 700);
    });
    attempt("list", function() {
        var list = add("list", "listbox", 1);
        check("list", list.type, "listbox");
        check("empty", list.numItems, 0);
        list.setItems([["Zulu", "z"], ["Alpha", "a"], ["Beta", "b"]]);
        check("first-label", list.getItemAt(0, false), "Zulu");
        check("first-value", list.getItemAt(0, true), "z");
        check("one", list.multipleSelection, false);
        list.currentValueIndices = 2;
        check("scalar", list.value, "b");
        list.multipleSelection = true;
        list.currentValueIndices = [0, 2];
        check("many", list.value.join(","), "z,b");
        check("indices", list.currentValueIndices.join(","), "0,2");
    });
    attempt("combo", function() {
        var f = add("choice", "combobox", 1);
        check("combo", f.type, "combobox");
        f.setItems([["German","de"],["Deutsch","de"],"Other"]);
        check("string-item", f.getItemAt(2, false), "Other");
        f.commitOnSelChange = true;
        f.currentValueIndices = 1;
        check("commit", f.commitOnSelChange, true);
        check("duplicate", f.currentValueIndices, 1);
        check("label", f.getItemAt(1, false), "Deutsch");
        check("export", f.value, "de");
    });
    attempt("free", function() {
        var f = add("free", "combobox", 1);
        f.setItems(["A","B"]);
        f.editable = true;
        f.value = "Custom";
        check("custom", f.value, "Custom");
        f.doNotSpellCheck = true;
        check("choice-spell", f.doNotSpellCheck, true);
        f.commitOnSelChange = false;
        check("deferred", f.commitOnSelChange, false);
    });
}
