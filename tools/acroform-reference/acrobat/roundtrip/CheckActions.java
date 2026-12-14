import java.io.File;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.*;
import org.apache.pdfbox.pdmodel.*;
import org.apache.pdfbox.pdmodel.interactive.form.PDAcroForm;
import org.apache.pdfbox.text.PDFTextStripper;

// Inspect the saved objects and normal appearances, without running a PDF script.
class CheckActions {
    static int checks;

    static void expect(String id, Object actual, Object expected) {
        if (!expected.equals(actual))
            throw new AssertionError(id + " expected " + expected + ", got " + actual);
        checks++;
    }

    static void field(PDAcroForm form, String name, String raw, String display) throws Exception {
        var field = form.getField(name);
        expect(name + " /V", field.getCOSObject().getString(COSName.V), raw);
        expect(name + " widgets", field.getWidgets().size(), 1);
        var ap = field.getWidgets().get(0).getNormalAppearanceStream();
        if (ap == null) throw new AssertionError(name + " missing appearance");
        try (var view = new PDDocument()) {
            var page = new PDPage();
            view.addPage(page);
            try (var content = new PDPageContentStream(view, page)) {
                content.drawForm(ap);
            }
            expect(name + " /AP/N", new PDFTextStripper().getText(view).strip(), display);
        }
    }

    static void script(COSDictionary owner, String trigger, String expected) throws Exception {
        var aa = owner.getCOSDictionary(COSName.AA);
        var action = trigger.equals("A") ? owner.getCOSDictionary(COSName.A)
            : aa == null ? null : aa.getCOSDictionary(COSName.getPDFName(trigger));
        if (action == null) throw new AssertionError("Missing action " + trigger);
        expect(trigger + " /S", action.getNameAsString(COSName.S), "JavaScript");
        var js = action.getDictionaryObject(COSName.JS);
        String text = js instanceof COSString s ? s.getString()
            : js instanceof COSStream stream ? stream.toTextString() : "";
        expect(trigger + " /JS", text.strip(), expected);
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) throw new IllegalArgumentException("Expected actions_saved.pdf");
        try (var doc = Loader.loadPDF(new File(args[0]))) {
            var catalog = doc.getDocumentCatalog();
            var form = catalog.getAcroForm(null);
            expect("field count", form.getFields().size(), 8);
            field(form, "bounded", "3", "[3]");
            field(form, "plusFour", "7", "7");
            field(form, "percentUS", "0.125", "12.50%");
            field(form, "percentDE", "0.125", "12,50%");
            field(form, "calendar", "29.02.2024", "29.02.2024");
            field(form, "clock", "23:59", "23:59");
            field(form, "detail", "Visible", "Visible");
            var bounded = form.getField("bounded");
            script(bounded.getCOSObject(), "K", "if (event.willCommit) event.rc = /^[0-9]+$/.test(event.value);");
            script(bounded.getCOSObject(), "V", "event.rc = Number(event.value) >= 0 && Number(event.value) <= 100;");
            script(bounded.getCOSObject(), "F", "event.value = '[' + event.value + ']';");
            script(bounded.getWidgets().get(0).getCOSObject(), "Fo", "event.target.textColor = color.blue;");
            script(bounded.getWidgets().get(0).getCOSObject(), "Bl", "event.target.textColor = color.black;");
            var sum = form.getField("plusFour");
            script(sum.getCOSObject(), "C", "event.value = Number(this.getField('bounded').value) + 4;");
            var order = form.getCOSObject().getCOSArray(COSName.getPDFName("CO"));
            expect("order size", order.size(), 1);
            expect("order target", order.get(0) instanceof COSObject ref && ref.getObject() == sum.getCOSObject(), true);
            script(form.getField("percentUS").getCOSObject(), "F", "AFPercent_Format(2, 0);");
            script(form.getField("percentDE").getCOSObject(), "F", "AFPercent_Format(2, 2);");
            script(form.getField("calendar").getCOSObject(), "F", "AFDate_FormatEx('dd.mm.yyyy');");
            script(form.getField("clock").getCOSObject(), "F", "AFTime_FormatEx('HH:MM');");
            var toggle = form.getField("toggle").getWidgets().get(0).getCOSObject();
            script(toggle, "A", "var f = this.getField('detail'); f.display = f.display === display.hidden ? display.visible : display.hidden;");
            String show = "this.getField('detail').display = display.visible;";
            script(doc.getPage(1).getCOSObject(), "O", show);
            script(doc.getPage(1).getCOSObject(), "C", show);
            script(catalog.getCOSObject(), "WS", show);
            System.out.println("PASS EVENT-01 FORMAT-02 ACTION-01 " + checks + " saved-object assertions");
        }
    }
}
