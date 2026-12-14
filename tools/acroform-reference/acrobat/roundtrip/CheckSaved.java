import java.io.File;
import java.util.ArrayList;
import java.util.List;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.cos.COSObject;
import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.pdmodel.PDPage;
import org.apache.pdfbox.pdmodel.PDPageContentStream;
import org.apache.pdfbox.pdmodel.interactive.form.PDAcroForm;
import org.apache.pdfbox.pdmodel.interactive.form.PDComboBox;
import org.apache.pdfbox.pdmodel.interactive.form.PDTextField;
import org.apache.pdfbox.text.PDFTextStripper;

// Inspect the saved form without viewer recalculation or PDFBox form fixups.
class CheckSaved {
    static void expect(String id, Object actual, Object expected) {
        if (!expected.equals(actual))
            throw new AssertionError(id + " expected " + expected + ", got " + actual);
    }

    static void field(PDAcroForm form, String name, String value, int count) throws Exception {
        field(form, name, value, count, value);
    }

    static void field(PDAcroForm form, String name, String value, int count, String display) throws Exception {
        var f = form.getField(name);
        if (name.equals("rate") || name.equals("currency") || name.equals("country")) {
            if (!(f instanceof PDComboBox combo)) throw new AssertionError(name + " missing combo");
            expect(name + " /V", combo.getValue(), List.of(value));
        } else {
            if (!(f instanceof PDTextField text)) throw new AssertionError(name + " missing text");
            expect(name + " /V", text.getValue(), value);
        }
        var widgets = f.getWidgets();
        expect(name + " widget count", widgets.size(), count);
        for (int i = 0; i < count; i++) {
            var ap = widgets.get(i).getNormalAppearanceStream();
            String id = name + " widget " + (i + 1) + " /AP/N";
            if (ap == null) throw new AssertionError(id + " missing");
            // Extract each stream in isolation, independent of the page's labels.
            try (var view = new PDDocument()) {
                var page = new PDPage();
                view.addPage(page);
                try (var content = new PDPageContentStream(view, page)) {
                    content.drawForm(ap);
                }
                expect(id, new PDFTextStripper().getText(view).strip(), display);
            }
        }
    }

    static void order(PDAcroForm form, List<String> expected) {
        var co = form.getCOSObject().getCOSArray(COSName.getPDFName("CO"));
        if (co == null) throw new AssertionError("missing /CO");
        var actual = new ArrayList<String>();
        for (var item : co) {
            if (!(item instanceof COSObject ref)) throw new AssertionError("direct /CO item");
            for (String name : expected) {
                if (ref.getObject() == form.getField(name).getCOSObject()) actual.add(name);
            }
        }
        expect("relative /CO order", actual, expected);
    }

    public static void main(String[] args) throws Exception {
        if (args.length == 0) throw new IllegalArgumentException("Expected saved PDF files");
        for (var path : args) {
            System.out.println("Checking " + path);
            try (var doc = Loader.loadPDF(new File(path))) {
                var form = doc.getDocumentCatalog().getAcroForm(null);
                if (form == null) throw new AssertionError("missing AcroForm");
                if (form.getField("first") != null) {
                    field(form, "first", "ABC\u00c4\u00d6\u00df\u20ac", 1);
                    field(form, "second", "123", 1);
                    System.out.println("PASS FONT-01 edited glyphs and unchanged second appearance");
                    continue;
                }
                if (form.getField("clock") != null) {
                    field(form, "amount", "0.125", 1, "12.50%");
                    field(form, "day", "2028-02-29", 1);
                    field(form, "clock", "00:00", 1);
                    System.out.println("PASS FORMAT-02 fraction, date and time");
                    continue;
                }
                boolean calc = form.getField("qty") != null || form.getField("total") != null;
                boolean repeated = form.getField("currency") != null || form.getField("sum") != null;
                if (form.getField("approval") != null) {
                    var sig = form.getField("approval");
                    expect("signature type", sig.getFieldType(), "Sig");
                    expect("signature widgets", sig.getWidgets().size(), 1);
                    field(form, "kunde.name", "Ada", 2);
                    field(form, "lieferung.name", "Depot", 1);
                    field(form, "country", "DE", 1, "Deutschland");
                    expect("checkbox", form.getField("consent").getValueAsString(), "Off");
                    System.out.println("PASS SIG-01 TREE-01 CHOICE-01 BUTTON-01");
                    continue;
                }
                if (form.getField("formatted") != null) {
                    field(form, "items.a", "2", 2);
                    field(form, "items.b", "3", 1);
                    field(form, "fee", "1", 1);
                    field(form, "copy", "2", 1);
                    field(form, "sumReset", "6", 1);
                    field(form, "units", "3", 1);
                    field(form, "subtotal", "6", 1);
                    field(form, "formatted", "7", 1, "[7]");
                    order(form, List.of("subtotal", "formatted"));
                    System.out.println("PASS RESET-01 FORMAT-01 raw 7 displayed [7]");
                    continue;
                }
                if (!calc && !repeated) throw new AssertionError("unknown fixture");
                if (calc) {
                    field(form, "qty", "3", 1);
                    field(form, "amount", "30", 1);
                    field(form, "rate", "HIGH", 1);
                    field(form, "total", "35", 1);
                    order(form, List.of("amount", "rate", "total"));
                    System.out.println("PASS CALC-01 4 values, 4 appearances, /CO");
                }
                if (repeated) {
                    var lines = new ArrayList<String>();
                    for (int i = 1; i <= 12; i++) {
                        field(form, "q" + i, i == 1 ? "3" : "1", 1);
                        field(form, "line" + i, i == 1 ? "30" : Integer.toString(i * 10), 1);
                        lines.add("line" + i);
                    }
                    field(form, "sum", "800", 1);
                    field(form, "currency", "MZN", 13);
                    lines.add("sum");
                    order(form, lines);
                    System.out.println("PASS AP-01 26 values, 38 appearances, /CO");
                }
            }
        }
    }
}
