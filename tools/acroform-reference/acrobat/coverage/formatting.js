// Use formatting.py inputs only. No injected action is executed.
function formatting(doc, check, edition) {
    attempt("focus", function() {
        var b = doc.addField("focus", "button", 1, [25, 700, 160, 650]);
        b.setAction("OnFocus", "/* widget focus */");
        check("focus-button", b.type, "button");
    });
    attempt("matrix", function() {
        var f = doc.getField("matrix");
        check("before", f.value, "Before");
        f.value = "After";
        check("after", f.value, "After");
    });
    var names = ["indent","tracking","scales","kern","ordered"];
    for (var i = 0; i < names.length; i++) {
        attempt(names[i], function() {
            var f = doc.getField(names[i]), parts = f.richValue, value = "";
            for (var j = 0; j < parts.length; j++) value += parts[j].text;
            check(names[i], value.replace(/\s+/g,""), names[i]==="ordered" ? "AVWA" : "AV");
        });
    }
}
