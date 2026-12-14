import java.io.File;
import java.util.List;
import java.util.Objects;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.*;
import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.pdmodel.interactive.form.*;

// Inspect the saved Acrobat fixture without PDFBox form fixups. These concrete
// encodings are expectations for this fixture, not general rules for writers.
class CheckAdvanced {
    private static int passed;

    static void expect(String id, Object actual, Object expected) {
        if (!Objects.equals(actual, expected))
            throw new AssertionError(id + " expected " + expected + ", got " + actual);
        passed++;
    }

    static void widgets(PDDocument doc, PDField field, int... pages) throws Exception {
        var widgets = field.getWidgets();
        var id = field.getFullyQualifiedName();
        expect(id + " count", widgets.size(), pages.length);
        for (int i = 0; i < pages.length; i++) {
            var widget = widgets.get(i).getCOSObject();
            if (widget != field.getCOSObject()) {
                expect(id + " parent " + i,
                    widget.getDictionaryObject(COSName.PARENT) == field.getCOSObject(), true);
            }
            for (int p = 0; p < doc.getNumberOfPages(); p++) {
                long count = doc.getPage(p).getAnnotations().stream()
                    .filter(a -> a.getCOSObject() == widget).count();
                expect(id + " widget " + i + " page " + p, count, pages[i] == p ? 1L : 0L);
            }
        }
    }

    static void radio(PDDocument doc, PDField field, boolean unison) throws Exception {
        widgets(doc, field, 0, 1, 0);
        var radio = (PDRadioButton) field;
        var id = field.getFullyQualifiedName();
        var d = field.getCOSObject();
        expect(id + " unison", radio.isRadiosInUnison(), unison);
        expect(id + " NoToggleToOff", (field.getFieldFlags() & (1 << 14)) != 0, true);
        expect(id + " /V", d.getNameAsString(COSName.V), unison ? "A" : "1");
        if (!unison) expect(id + " /Opt", radio.getExportValues(), List.of("A", "A", "B"));
        String[] states = unison ? new String[]{"A","A","Off"} : new String[]{"Off","1","Off"};
        for (int i = 0; i < states.length; i++) {
            var w = field.getWidgets().get(i);
            expect(id + " /AS " + i, w.getAppearanceState(), COSName.getPDFName(states[i]));
            // Acrobat may omit an explicit Off drawing for an empty background.
            // Always check the on-state stream, even for an unselected widget.
            var ap = w.getCOSObject().getCOSDictionary(COSName.AP).getCOSDictionary(COSName.N);
            var on = unison ? (i == 2 ? "B" : "A") : Integer.toString(i);
            expect(id + " /AP/N/" + on + " " + i,
                ap.getDictionaryObject(COSName.getPDFName(on)) instanceof COSStream, true);
            if (ap.containsKey(COSName.OFF)) {
                expect(id + " /AP/N/Off " + i,
                    ap.getDictionaryObject(COSName.OFF) instanceof COSStream, true);
            } else if (states[i].equals("Off")) {
                System.out.println(id + " widget " + i + " /AS /Off without explicit /Off drawing");
            }
        }
    }

    static void signature(PDDocument doc, PDField sig, boolean seed) throws Exception {
        widgets(doc, sig, 1);
        expect("approval type", sig.getFieldType(), "Sig");
        var dict = sig.getCOSObject();
        expect("unsigned", dict.getDictionaryObject(COSName.V), null);
        if (seed) {
            var lock = dict.getCOSDictionary(COSName.getPDFName("Lock"));
            expect("lock action", lock.getNameAsString(COSName.getPDFName("Action")), "Include");
            var names = lock.getCOSArray(COSName.FIELDS);
            expect("lock targets", names.size(), 2);
            expect("lock first", names.getString(0), "order.section.first");
            expect("lock second", names.getString(1), "quantity");
            var sv = dict.getCOSDictionary(COSName.getPDFName("SV"));
            expect("digest", sv.getCOSArray(COSName.getPDFName("DigestMethod")).getName(0), "SHA256");
            expect("reason", sv.getCOSArray(COSName.getPDFName("Reasons")).getString(0), "Reviewed");
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1 && !(args.length == 2 && args[1].equals("--seed")))
            throw new IllegalArgumentException("CheckAdvanced advanced_saved.pdf [--seed]");
        try (var doc = Loader.loadPDF(new File(args[0]))) {
            var form = doc.getDocumentCatalog().getAcroForm(null);
            expect("page count", doc.getNumberOfPages(), 2);
            var first = (PDTextField) form.getField("order.section.first");
            var second = (PDTextField) form.getField("order.section.second");
            var outside = (PDTextField) form.getField("order.outer");
            widgets(doc, first, 0, 1);
            widgets(doc, second, 0);
            widgets(doc, outside, 0);
            expect("first parent", first.getParent().getFullyQualifiedName(), "order.section");
            expect("first required", first.getFieldFlags(), 2);
            expect("second optional", second.getFieldFlags(), 0);
            expect("outer readonly", outside.getFieldFlags(), 1);
            expect("first limit", first.getMaxLen(), 6);
            expect("second limit", second.getMaxLen(), 5);
            for (var field : List.of(first, second, outside)) {
                String name = field.getFullyQualifiedName();
                expect(name + " /DV", field.getDefaultValue(), field == outside ? "parent" : "child");
                expect(name + " /V", field.getValue(), field == outside ? "shared" : "child");
            }
            radio(doc, form.getField("single"), false);
            radio(doc, form.getField("together"), true);
            var languages = (PDListBox) form.getField("languages");
            expect("multi", languages.isMultiSelect(), true);
            expect("languages /I", languages.getSelectedOptionsIndex(), List.of(1, 2));
            expect("languages /V", languages.getValue(), List.of("de","es"));
            expect("languages labels", languages.getOptionsDisplayValues(),
                List.of("English","Deutsch","Espanol"));
            var combo = (PDComboBox) form.getField("quantity");
            expect("quantity editable", combo.isEdit(), true);
            expect("quantity deferred", combo.isCommitOnSelChange(), false);
            expect("quantity /V", combo.getValue(), List.of("8"));
            expect("quantity /Opt", combo.getOptionsExportValues(), List.of("4","12"));
            expect("quantity /I absent", combo.getCOSObject().containsKey(COSName.I), false);
            var dup = (PDListBox) form.getField("duplicate");
            expect("duplicate immediate", dup.isCommitOnSelChange(), true);
            expect("duplicate /I", dup.getSelectedOptionsIndex(), List.of(1));
            expect("duplicate /V", dup.getValue(), List.of("DE"));
            expect("duplicate exports", dup.getOptionsExportValues(), List.of("DE","DE","GB"));
            expect("duplicate labels", dup.getOptionsDisplayValues(), List.of("Home","Office","Other"));
            signature(doc, form.getField("approval"), args.length == 2);
            System.out.println(args[0] + " " + passed + " checks passed"
                + (args.length == 2 ? " including SIG-02" : " (SIG-02 console-only, skipped)"));
        }
    }
}
