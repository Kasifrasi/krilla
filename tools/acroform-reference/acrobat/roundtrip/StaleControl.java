import java.io.File;
import org.apache.pdfbox.Loader;

// Keep /V=MZN but substitute an earlier EUR drawing for the last widget.
class StaleControl {
    public static void main(String[] args) throws Exception {
        try (var doc = Loader.loadPDF(new File("repeated_choice_saved.pdf"));
             var original = Loader.loadPDF(new File("repeated_choice.pdf"))) {
            var dst = doc.getDocumentCatalog().getAcroForm(null).getField("currency");
            var src = original.getDocumentCatalog().getAcroForm(null).getField("currency");
            dst.getWidgets().get(12).setAppearance(src.getWidgets().get(12).getAppearance());
            doc.save("stale.pdf");
        }
    }
}
