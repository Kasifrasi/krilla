// Acrobat JavaScript. Only use the synthetic PDFs from run.py.
function richReference(doc) {
    if (doc.numFields || (doc.numPages !== 2 && doc.numPages !== 3)) throw Error("Expected blank test pages");
    var cases = [
        ["plain", {}], ["blue", {textColor:color.blue}], ["large", {textSize:20}],
        ["right", {alignment:"right"}], ["underline", {underline:true}],
        ["strike", {strikethrough:true}], ["spaces", {}]
    ];
    var extended = doc.numPages === 3;
    if (extended) {
        cases.push(["double", {underline:"double"}], ["word", {underline:"word"}],
            ["doubleWord", {underline:"double word"}],
            ["combined", {underline:"double word", strikethrough:true}]);
    }
    for (var i = 0; i < cases.length; i++) {
        var slot = i < 6 ? i : (i === 6 ? (extended ? 19 : 9) : i + 8);
        var top = 768 - 92 * (slot % 8);
        var field = doc.addField(cases[i][0], "text", Math.floor(slot / 8), [24, top, 344, top - 80]);
        field.multiline = true;
        field.richText = true;
        field.textSize = 12;
        var span = cases[i][1];
        span.text = field.name === "spaces" ? "AV   WA" : "AV WA";
        field.richValue = [span];
    }
}

// Exercise the public Span interface. It may discard properties it cannot
// represent. This is deliberately separate from saving without a field edit.
function richProbe(doc, edit) {
    var rows = [];
    for (var i = 0; i < doc.numFields; i++) {
        var name = doc.getNthFieldName(i), f = doc.getField(name);
        var row = {name:name};
        try {
            var spans = f.richValue;
            if (!f.richText || !spans || !spans.length) throw Error("no rich spans");
            row.text = "";
            for (var j = 0; j < spans.length; j++) row.text += spans[j].text;
            var first = spans[0];
            row.size = first.textSize;
            row.align = first.alignment;
            row.underline = first.underline;
            row.strike = first.strikethrough;
            row.color = first.textColor;
            if (edit) {
                first.text = "!" + first.text;
                f.richValue = spans;
                row.after = f.valueAsString;
            }
        } catch (e) { row.error = String(e); }
        rows.push(row);
    }
    return rows;
}
