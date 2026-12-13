import java.io.File;
import java.util.Map;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.COSDictionary;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.cos.COSObject;
import org.apache.pdfbox.pdmodel.PDDocument;

/** Check the original field and annotation dictionaries without PDFBox form fixups. */
class VerifyActionOwners {
    private final PDDocument doc;
    private final COSDictionary form;

    private VerifyActionOwners(PDDocument doc) {
        this.doc = doc;
        form = doc.getDocumentCatalog().getCOSObject().getCOSDictionary(COSName.ACRO_FORM);
        check(form != null, "Missing /AcroForm");
    }

    private static void check(boolean valid, String message) {
        if (!valid) throw new AssertionError(message);
    }

    private static COSDictionary entry(COSDictionary owner, COSName key, int index, int size) {
        var array = owner.getCOSArray(key);
        String path = "/" + key.getName() + "[" + index + "]";
        check(array != null && array.size() == size, path + " expected array size " + size);
        check(array.get(index) instanceof COSObject, path + " must be indirect");
        check(array.getObject(index) instanceof COSDictionary, path + " must reference a dictionary");
        return (COSDictionary) array.getObject(index);
    }

    private COSDictionary field(int index, int count, String name) {
        var field = entry(form, COSName.FIELDS, index, count);
        check(name.equals(field.getString(COSName.T)), "Expected top-level field " + name);
        check(!field.containsKey(COSName.PARENT), name + " unexpected /Parent");
        return field;
    }

    private static COSDictionary child(COSDictionary parent, int index, int count) {
        var kid = entry(parent, COSName.KIDS, index, count);
        check(kid.getItem(COSName.PARENT) instanceof COSObject
                && kid.getDictionaryObject(COSName.PARENT) == parent, "Wrong /Parent");
        return kid;
    }

    private void widget(COSDictionary widget, int pageIndex, int index, int count) {
        var page = doc.getPage(pageIndex).getCOSObject();
        check(COSName.WIDGET.equals(widget.getCOSName(COSName.SUBTYPE)), "Expected /Widget");
        check(widget.getItem(COSName.P) instanceof COSObject
                && widget.getDictionaryObject(COSName.P) == page, "Wrong widget /P");
        check(entry(page, COSName.ANNOTS, index, count) == widget, "Wrong widget in /Annots");
    }

    private static COSDictionary separateWidget(COSDictionary field, int index, int count) {
        check(!field.containsKey(COSName.SUBTYPE), "Separate field must not be a widget");
        var w = child(field, index, count);
        check(!w.containsKey(COSName.T) && !w.containsKey(COSName.FT),
                "Separate widget must not carry the field name or type");
        return w;
    }

    private void order(COSDictionary... fields) {
        if (fields.length == 0) check(!form.containsKey(COSName.CO), "Unexpected /CO");
        for (int i = 0; i < fields.length; i++) {
            check(entry(form, COSName.CO, i, fields.length) == fields[i], "Wrong /CO entry " + i);
        }
    }

    private static void actions(COSDictionary owner, Map<String, String> expected) {
        if (expected.isEmpty()) {
            check(!owner.containsKey(COSName.AA), "Unexpected /AA");
            return;
        }
        var aa = owner.getCOSDictionary(COSName.AA);
        check(aa != null && aa.size() == expected.size(), "Expected /AA keys " + expected.keySet());
        expected.forEach((key, source) -> {
            var action = aa.getCOSDictionary(COSName.getPDFName(key));
            check(action != null, "Missing /AA /" + key);
            // The button and nested fixtures mix native actions with scripts.
            if (source.equals("ResetForm") || source.equals("SubmitForm")) {
                check(source.equals(action.getNameAsString(COSName.S)), "Expected /" + source);
            } else {
                check("JavaScript".equals(action.getNameAsString(COSName.S))
                        && source.equals(action.getString(COSName.JS)), "Wrong script for /" + key);
            }
        });
    }

    private void merged() {
        var qty = field(0, 3, "quantity");
        var total = field(1, 3, "total");
        var subtotal = field(2, 3, "subtotal");
        order(subtotal, total);
        for (int i = 0; i < 3; i++) {
            var f = entry(form, COSName.FIELDS, i, 3);
            check(!f.containsKey(COSName.KIDS), "Merged widget has /Kids");
            widget(f, 0, i, 3);
        }
        actions(qty, Map.of("K", "event.rc = true;", "V", "event.rc = /^\\d+$/.test(event.value);",
                "Fo", "var focused = true;"));
        actions(total, Map.of("C", "event.value = Number(this.getField('subtotal').value) + 1;",
                "F", "event.value = '[' + event.value + ']';"));
        actions(subtotal, Map.of("C", "event.value = Number(this.getField('quantity').value) * 2;"));
    }

    private void isolated(String key) {
        var f = field(0, 1, "value");
        var w = separateWidget(f, 0, 1);
        widget(w, 0, 0, 1);
        check("5".equals(f.getString(COSName.V)), "Field value lost");
        var expected = Map.of(key, "/* trigger */");
        actions(f, key.equals("Fo") ? Map.of() : expected);
        actions(w, key.equals("Fo") ? expected : Map.of());
        if (key.equals("C")) order(f);
        else order();
    }

    private void localEvents() {
        var notes = field(0, 1, "notes");
        order();
        actions(notes, Map.of());
        var first = separateWidget(notes, 0, 2);
        var second = separateWidget(notes, 1, 2);
        widget(first, 0, 0, 2);
        widget(second, 0, 1, 2);
        actions(first, Map.of("E", "enter()", "X", "exit()", "D", "press()",
                "U", "release()", "Fo", "focus()", "Bl", "blur()"));
        actions(second, Map.of());
    }

    private COSDictionary sum(int index, String name) {
        var group = field(index, 2, name);
        actions(group, Map.of());
        var sum = child(group, 0, 1);
        check("sum".equals(sum.getString(COSName.T)), "Missing " + name + ".sum");
        actions(sum, Map.of("C", name));
        return sum;
    }

    private void nested() {
        var first = sum(0, "first");
        var second = sum(1, "second");
        order(second, first);
        check(!second.containsKey(COSName.KIDS) && !second.containsKey(COSName.SUBTYPE),
                "second.sum has no widget");
        for (int i = 0; i < 2; i++) {
            var w = separateWidget(first, i, 2);
            widget(w, i, 0, 1);
            actions(w, Map.of("D", "ResetForm", "Fo", "focus" + (i + 1) + "()"));
        }
    }

    private void buttons() {
        order();
        var group = field(0, 6, "checkboxes");
        actions(group, Map.of());
        // Include and exclude filters on the reset buttons, then PDF, HTML and XFDF.
        String[] names = {"checkbox1", "checkbox2", "reset1", "reset2", "submit1", "submit2", "submit3"};
        int[] flags = {0, 1, 2048, 4, 33};
        for (int i = 0; i < 7; i++) {
            var f = i < 2 ? child(group, i, 2) : field(i - 1, 6, names[i]);
            check(names[i].equals(f.getString(COSName.T)), "Wrong button name at " + i);
            actions(f, Map.of());
            var w = separateWidget(f, 0, 1);
            widget(w, 0, i, 7);
            actions(w, i < 2 ? Map.of() : Map.of("D", i < 4 ? "ResetForm" : "SubmitForm"));
            if (i >= 2) {
                var press = w.getCOSDictionary(COSName.AA).getCOSDictionary(COSName.D);
                check(press.getInt(COSName.FLAGS, 0) == flags[i - 2], "Wrong /Flags on button " + i);
                if (i == 4) {
                    check(!press.containsKey(COSName.FIELDS), "Submit PDF should include all fields");
                } else {
                    var fields = press.getCOSArray(COSName.FIELDS);
                    check(fields != null && fields.size() == 1
                            && "checkboxes.checkbox1".equals(fields.getString(0)), "Wrong field filter");
                }
                if (i >= 4) {
                    var spec = press.getCOSDictionary(COSName.F);
                    String url = i == 4 ? "https://example.com" : "https://example.net";
                    check(spec != null && "URL".equals(spec.getNameAsString(COSName.FS))
                            && url.equals(spec.getString(COSName.F)), "Wrong submit target");
                }
            }
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length == 0) throw new IllegalArgumentException("Expected Krilla action snapshots");
        for (String path : args) {
            var file = new File(path);
            try (var doc = Loader.loadPDF(file)) {
                var verifier = new VerifyActionOwners(doc);
                switch (file.getName()) {
                    case "forms_button_actions.txt", "forms_button_actions.pdf" -> verifier.buttons();
                    case "actions.pdf", "actions_A4.pdf", "actions_A4E.pdf", "actions_A4F.pdf" -> verifier.merged();
                    case "widget_events.pdf" -> verifier.localEvents();
                    case "nested_actions.pdf" -> verifier.nested();
                    case "trigger_K.pdf", "trigger_F.pdf", "trigger_V.pdf", "trigger_C.pdf", "trigger_Fo.pdf" ->
                            verifier.isolated(file.getName().substring("trigger_".length(), file.getName().length() - 4));
                    default -> throw new IllegalArgumentException("Unknown fixture " + path);
                }
                System.out.println("Verified action owners and calculation order in " + path);
            }
        }
    }
}
