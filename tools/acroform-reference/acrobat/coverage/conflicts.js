// Read only the deliberately inconsistent copy produced by controls.py.
// Report logical API state, not the pixels of the rendered widget.
function conflicts(doc, check, edition) {
    attempt("checkbox", function () {
        var box = doc.getField("active");
        check("box-as", Boolean(box.isBoxChecked(0)), false);
    });
    attempt("radio", function () {
        var radio = doc.getField("single");
        check("radio-as", Boolean(radio.isBoxChecked(1)), true);
        check("radio-off", Boolean(radio.isBoxChecked(0)), false);
    });
    attempt("list", function () {
        var list = doc.getField("list");
        check("list-v", String(list.value), "z,b");
        check("list-i", String(list.currentValueIndices), "0,2");
    });
}
