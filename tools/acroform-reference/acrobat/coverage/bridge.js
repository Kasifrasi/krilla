// Acrobat JS, injected on a synthetic fixture only. No privileged operations.
function runCoverage(doc, suite, edition) {
    var rows = [];
    function check(id, actual, expected) {
        var a = String(actual), b = String(expected);
        rows.push([encodeURIComponent(id), a === b ? "PASS" : "FAIL",
                   encodeURIComponent(a), encodeURIComponent(b)].join(":"));
    }
    function attempt(group, task) {
        try {
            task();
        } catch (e) {
            check("ERROR-" + group, String(e) + " at " + e.lineNumber, "no exception");
        }
    }
    /* SUITE */
    attempt("suite", function() { suite(doc, check, edition); });
    doc.info.Subject = "coverage|" + rows.join("|");
}
