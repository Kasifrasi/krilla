import java.io.File;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.cos.COSStream;
import org.apache.pdfbox.pdmodel.interactive.action.PDActionJavaScript;

/** Decode long scripts through PDFBox at all four attachment points. */
class VerifyScriptStreams {
    static void check(Object value, String owner) {
        String expected = "/*" + "ä🦀".repeat(6000) + "*/\r\n// " + owner;
        if (!(value instanceof PDActionJavaScript script)
                || !(script.getCOSObject().getDictionaryObject(COSName.JS) instanceof COSStream)
                || !expected.equals(script.getAction())) {
            throw new AssertionError("Script stream mismatch for " + owner);
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length == 0) throw new IllegalArgumentException("Expected long_scripts PDF files");
        for (String file : args) {
            try (var doc = Loader.loadPDF(new File(file))) {
                var catalog = doc.getDocumentCatalog();
                var field = catalog.getAcroForm(null).getField("notes");
                check(catalog.getOpenAction(), "open");
                check(catalog.getNames().getJavaScript().getNames().get("helpers"), "document");
                check(field.getActions().getV(), "validate");
                check(field.getWidgets().get(0).getActions().getFo(), "focus");
                System.out.println("Verified four script streams in " + file);
            }
        }
    }
}
