// Acrobat Pro, two-page Letter fixture from actions.py. No submit, import,
// save, network, UI actions or stored scripts. Named pages are pre-authored.
function actions(doc, check, edition) {
    function text(name, y) {
        return doc.addField(name, "text", 0, [40, y, 246, y - 22]);
    }
    attempt("reset", function () {
        var first = text("scope.first", 752);
        var nested = text("scope.inner.last", 722);
        var outside = text("other.first", 692);
        first.defaultValue = "initial";
        first.value = "edited";
        nested.defaultValue = "deep";
        nested.value = "changed";
        outside.defaultValue = "elsewhere";
        outside.value = "untouched";
        check("qualified", doc.getField("scope.first").name, "scope.first");
        check("initialValue", doc.getField("scope.first").value, "edited");
        check("missingTarget", doc.getField("scope.absent") === null, true);
        doc.resetForm(["scope.first"]);
        check("resetLeaf", first.value, "initial");
        check("resetSibling", nested.value, "changed");
        check("resetOther", outside.value, "untouched");
        first.value = "revised";
        doc.resetForm(["scope"]);
        check("resetGroup", first.value, "initial");
        check("resetDescendant", nested.value, "deep");
        check("resetOutside", outside.value, "untouched");
        var absent = text("blank", 662);
        absent.value = "remove me";
        var btn = doc.addField("restore", "button", 0, [40, 632, 246, 610]);
        btn.buttonSetCaption("Keep caption");
        first.value = "changed again";
        doc.resetForm();
        check("resetAllOne", first.value, "initial");
        check("resetAllTwo", outside.value, "elsewhere");
        check("resetNoDefault", absent.value, "");
        check("resetButton", btn.buttonGetCaption(), "Keep caption");
    });
    attempt("coordinates", function () {
        var btn = doc.addField("source", "button", 0, [40, 602, 246, 580]);
        btn.submitName = "point";
        check("submitPrefix", btn.submitName, "point");
        check("widgetOrigin", btn.rect[0] + "," + btn.rect[1], "40,602");
        var quiet = doc.addField("quiet", "button", 0, [40, 572, 246, 550]);
        quiet.submitName = " ";
        check("blankPrefix", quiet.submitName, " ");
    });
    attempt("buttonFaces", function () {
        var b = doc.addField("faces", "button", 0, [40, 542, 246, 520]);
        b.buttonSetCaption("Normal", 0);
        b.buttonSetCaption("Down", 1);
        b.buttonSetCaption("Over", 2);
        check("faceNormal", b.buttonGetCaption(0), "Normal");
        check("faceDown", b.buttonGetCaption(1), "Down");
        check("faceOver", b.buttonGetCaption(2), "Over");
    });
    attempt("fit", function () {
        var b = doc.addField("fit", "button", 0, [40, 512, 246, 490]);
        b.buttonScaleWhen = scaleWhen.tooBig;
        check("fitLarge", b.buttonScaleWhen, scaleWhen.tooBig);
        b.buttonScaleWhen = scaleWhen.tooSmall;
        check("fitSmall", b.buttonScaleWhen, scaleWhen.tooSmall);
        b.buttonScaleWhen = scaleWhen.never;
        check("fitNever", b.buttonScaleWhen, scaleWhen.never);
        b.buttonScaleWhen = scaleWhen.always;
        check("fitAlways", b.buttonScaleWhen, scaleWhen.always);
        b.buttonScaleHow = scaleHow.anamorphic;
        check("fitStretch", b.buttonScaleHow, scaleHow.anamorphic);
        b.buttonScaleHow = scaleHow.proportional;
        check("fitProportional", b.buttonScaleHow, scaleHow.proportional);
        b.buttonAlignX = 25;
        b.buttonAlignY = 75;
        check("fitLeft", b.buttonAlignX, 25);
        check("fitBottom", b.buttonAlignY, 75);
        b.buttonFitBounds = false;
        check("fitInset", b.buttonFitBounds, false);
        b.buttonFitBounds = true;
        check("fitEdge", b.buttonFitBounds, true);
    });
    attempt("options", function () {
        var choice = doc.addField("country", "listbox", 0, [40, 482, 246, 420]);
        choice.setItems([["Germany", "DE"], ["Austria", "AT"]]);
        choice.currentValueIndices = 1;
        check("choiceExport", choice.value, "AT");
        check("choiceLabel", choice.getItemAt(1, false), "Austria");
    });
    attempt("templates", function () {
        var visible = doc.getTemplate("Visible");
        var hidden = doc.getTemplate("Sheet");
        check("pageCount", doc.numPages, 2);
        check("visibleNamed", visible.name, "Visible");
        check("visiblePage", visible.hidden, false);
        check("hiddenNamed", hidden.name, "Sheet");
        check("hiddenPage", hidden.hidden, true);
    });
}
