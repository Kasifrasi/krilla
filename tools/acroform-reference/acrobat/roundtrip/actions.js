// Acrobat Pro console, fresh two-page Letter file, automatic calculations on.
// Manual follow-up: enter 101 into bounded and press Tab. The original 3
// and 7 must survive. Click toggle twice to hide and then restore detail.
function actions(doc, check) {
    if (doc.numPages != 2 || doc.numFields != 0) throw Error("Need two empty pages");
    function text(name, y) {
        return doc.addField(name, "text", 0, [48, y, 270, y - 28]);
    }
    var bounded = text("bounded", 740);
    var result = text("plusFour", 698);
    result.readonly = true;
    result.setAction("Calculate", "event.value = Number(this.getField('bounded').value) + 4;");
    bounded.setAction("Keystroke", "if (event.willCommit) event.rc = /^[0-9]+$/.test(event.value);");
    bounded.setAction("Validate", "event.rc = Number(event.value) >= 0 && Number(event.value) <= 100;");
    bounded.setAction("Format", "event.value = '[' + event.value + ']';");
    bounded.value = 100;
    check("EVENT-01.upper-bound", bounded.value, 100);
    check("EVENT-01.upper-sum", result.value, 104);
    bounded.value = 0;
    check("EVENT-01.lower-sum", result.value, 4);
    bounded.value = 3;
    check("EVENT-01.before", bounded.value, 3);
    check("EVENT-01.before-sum", result.value, 7);
    bounded.value = 101;
    check("EVENT-01.reject", bounded.value, 3);
    check("EVENT-01.reject-sum", result.value, 7);

    // Both decimal conventions are requested explicitly, independently of
    // the machine locale. Inspect formatted appearance streams separately.
    var us = text("percentUS", 640);
    var de = text("percentDE", 598);
    us.setAction("Format", "AFPercent_Format(2, 0);");
    de.setAction("Format", "AFPercent_Format(2, 2);");
    us.value = 0.125;
    de.value = 0.125;
    check("FORMAT-02.raw-us", us.value, 0.125);
    check("FORMAT-02.raw-de", de.value, 0.125);
    var date = text("calendar", 556);
    date.setAction("Format", "AFDate_FormatEx('dd.mm.yyyy');");
    date.value = "29.02.2024";
    check("FORMAT-02.leap", date.value, "29.02.2024");
    var time = text("clock", 514);
    time.setAction("Format", "AFTime_FormatEx('HH:MM');");
    time.value = "23:59";
    check("FORMAT-02.clock", time.value, "23:59");
    check("FORMAT-02.midnight", util.printd("HH:MM", new Date(2024, 1, 29, 0, 5)), "00:05");
    check("FORMAT-02.noon", util.printd("hh:MM tt", new Date(2024, 1, 29, 12, 5)), "12:05 pm");

    var detail = text("detail", 452);
    detail.value = "Visible";
    var toggle = doc.addField("toggle", "button", 0, [48, 410, 270, 382]);
    toggle.buttonSetCaption("Toggle detail");
    toggle.setAction("MouseUp", "var f = this.getField('detail'); f.display = f.display === display.hidden ? display.visible : display.hidden;");
    bounded.setAction("OnFocus", "event.target.textColor = color.blue;");
    bounded.setAction("OnBlur", "event.target.textColor = color.black;");
    detail.display = display.hidden;
    check("ACTION-01.hidden", detail.display, display.hidden);
    detail.display = display.visible;
    check("ACTION-01.visible", detail.display, display.visible);
    doc.setPageAction(1, "Open", "this.getField('detail').display = display.visible;");
    doc.setPageAction(1, "Close", "this.getField('detail').display = display.visible;");
    doc.setAction("WillSave", "this.getField('detail').display = display.visible;");
    check("ACTION-01.fields", doc.numFields, 8);
}
actions(this, function(id,a,b){console.println(id+" "+(String(a)===String(b)?"PASS":"FAIL")+" actual="+a+" expected="+b);});
