// Select all and run once in Acrobat Pro on a blank two-page US Letter document.
// Built-in Helvetica is an Adobe editing baseline, not an embedded font test.
function layout(doc, check) {
    if (Number(doc.numPages) !== 2 || Number(doc.numFields) !== 0) {
        throw new Error("Open an empty two-page test document first.");
    }
    function text(name, page, rect) {
        var f = doc.addField(name, "text", page, rect);
        f.textFont = font.Helv;
        f.textSize = 14;
        f.textColor = color.black;
        f.strokeColor = color.transparent;
        f.fillColor = color.white;
        return f;
    }
    var labels = ["left", "center", "right"];
    for (var i = 0; i < labels.length; i++) {
        var top = 740 - i * 48;
        var f = text("align" + i, 0, [48, top, 348, top - 32]);
        f.alignment = labels[i];
        f.value = "ABC";
        check("TEXT-01." + labels[i], f.alignment, labels[i]);
    }
    var lines = text("lines", 0, [48, 590, 348, 510]);
    lines.multiline = true;
    lines.doNotScroll = true;
    lines.value = "K\u00f6ln\rZ\u00fcrich";
    check("TEXT-01.lines", String(lines.value).replace(/\r\n?|\n/g, "/"), "K\u00f6ln/Z\u00fcrich");
    check("TEXT-01.fixed", lines.doNotScroll, true);

    var code = text("combCode", 0, [48, 470, 288, 438]);
    code.charLimit = 6;
    code.comb = true;
    code.value = "ABCDE";
    check("TEXT-01.short", code.value, "ABCDE");
    code.value = "ABCDEF";
    check("TEXT-01.full", code.value, "ABCDEF");
    check("TEXT-01.cells", code.comb, true);
    check("TEXT-01.limit", code.charLimit, 6);

    var edit = text("editFont", 0, [48, 400, 348, 364]);
    edit.textSize = 0;
    edit.value = "ABC";
    check("FONT-01.initial", edit.value, "ABC");
    edit.value = "ABC\u00c4\u00d6\u00df\u20ac";
    check("FONT-01.extended", edit.value, "ABC\u00c4\u00d6\u00df\u20ac");
    check("FONT-01.auto", edit.textSize, 0);

    var rich = text("rich", 1, [48, 740, 348, 684]);
    rich.richText = true;
    rich.richValue = [
        {text:"Alpha ", textSize:14, fontWeight:400},
        {text:"Beta", textSize:14, fontWeight:700}
    ];
    check("RICH-01.enabled", rich.richText, true);
    check("RICH-01.plain", rich.value, "Alpha Beta");
    var spans = rich.richValue;
    check("RICH-01.bold", spans[spans.length - 1].fontWeight >= 700, true);

    var turn = text("quarterTurn", 1, [48, 640, 90, 460]);
    turn.rotation = 90;
    turn.strokeColor = color.red;
    turn.lineWidth = 2;
    turn.value = "Rotate";
    check("STYLE-01.turn", turn.rotation, 90);
    check("STYLE-01.border", turn.lineWidth, 2);

    var button = doc.addField("preview", "button", 1, [152, 640, 352, 596]);
    button.textSize = 14;
    button.textColor = color.black;
    button.fillColor = color.white;
    button.highlight = highlight.p;
    button.buttonSetCaption("Ready", 0);
    button.buttonSetCaption("Pressed", 1);
    button.buttonSetCaption("Hover", 2);
    for (var n = 0; n < 3; n++) {
        check("STYLE-01.caption" + n, button.buttonGetCaption(n), ["Ready", "Pressed", "Hover"][n]);
    }
}

layout(this, function(id,a,b){console.println(id+" "+(String(a)===String(b)?"PASS":"FAIL")+" actual="+a+" expected="+b);});
