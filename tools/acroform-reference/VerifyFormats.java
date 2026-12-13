import java.io.File;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.pdmodel.PDPage;
import org.apache.pdfbox.pdmodel.PDPageContentStream;
import org.apache.pdfbox.pdmodel.interactive.action.PDActionJavaScript;
import org.apache.pdfbox.pdmodel.interactive.form.PDField;
import org.apache.pdfbox.text.PDFTextStripper;

/** Read the original field actions and single-line appearances without executing scripts. */
class VerifyFormats {
    record Format(String name, String prefix, String suffix) {}

    static void action(Object action, String expected, String where) {
        if (!(action instanceof PDActionJavaScript js) || !expected.equals(js.getAction())) {
            throw new AssertionError(where + " expected " + expected);
        }
    }

    static String label(PDField field) throws Exception {
        var widgets = field.getWidgets();
        if (widgets.size() != 1 || widgets.get(0).getNormalAppearanceStream() == null) {
            throw new AssertionError("Expected one normal appearance for " + field.getFullyQualifiedName());
        }
        try (var view = new PDDocument()) {
            var page = new PDPage();
            view.addPage(page);
            try (var content = new PDPageContentStream(view, page)) {
                content.drawForm(widgets.get(0).getNormalAppearanceStream());
            }
            return new PDFTextStripper().getText(view).strip();
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1 && args.length != 7) {
            throw new IllegalArgumentException("file.pdf [amount label day label clock label]");
        }
        var formats = new Format[] {
            new Format("amount", "AFPercent_", "(2, 1);"),
            new Format("day", "AFDate_", "Ex(\"yyyy-mm-dd\");"),
            new Format("clock", "AFTime_", "Ex(\"HH:MM\");")
        };
        try (var doc = Loader.loadPDF(new File(args[0]))) {
            var form = doc.getDocumentCatalog().getAcroForm(null);
            int i = 1;
            for (var fmt : formats) {
                String where = args[0] + " " + fmt.name();
                var field = form.getField(fmt.name());
                if (field == null || field.getActions() == null) throw new AssertionError(where + " missing /AA");
                var aa = field.getActions();
                action(aa.getK(), fmt.prefix() + "Keystroke" + fmt.suffix(), where + " /AA/K");
                action(aa.getF(), fmt.prefix() + "Format" + fmt.suffix(), where + " /AA/F");
                String value = field.getCOSObject().getString(COSName.V);
                String text = label(field);
                System.out.printf("%s /V=[%s] /AP=[%s]%n", where, value, text);
                if (value == null || (args.length > 1 && (!args[i].equals(value) || !args[i + 1].equals(text)))) {
                    throw new AssertionError(where + " unexpected /V or /AP");
                }
                i += 2;
            }
        }
    }
}
