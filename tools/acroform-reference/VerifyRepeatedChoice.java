import java.io.File;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.pdmodel.PDPage;
import org.apache.pdfbox.pdmodel.PDPageContentStream;
import org.apache.pdfbox.pdmodel.interactive.form.PDComboBox;
import org.apache.pdfbox.text.PDFTextStripper;

// For single-line, unrotated combo boxes with a short, text-based normal appearance.
// Read both the shared export value and each widget's original drawing without fixups.
class VerifyRepeatedChoice {
    public static void main(String[] args) throws Exception {
        if (args.length < 5) {
            throw new IllegalArgumentException("field count export-value display-label file.pdf ...");
        }
        int count = Integer.parseInt(args[1]);
        if (count < 2) throw new IllegalArgumentException("Expected repeated widgets");
        for (int i = 4; i < args.length; i++) {
            try (var doc = Loader.loadPDF(new File(args[i]))) {
                var form = doc.getDocumentCatalog().getAcroForm(null);
                if (form == null || !(form.getField(args[0]) instanceof PDComboBox combo)
                        || !combo.getValue().equals(java.util.List.of(args[2]))) {
                    throw new AssertionError(args[i] + " missing combo box or unexpected /V");
                }
                var widgets = combo.getWidgets();
                if (widgets.size() != count) throw new AssertionError(args[i] + " unexpected widget count");
                for (int j = 0; j < count; j++) {
                    var normal = widgets.get(j).getNormalAppearanceStream();
                    String id = args[i] + " widget " + (j + 1);
                    if (normal == null) throw new AssertionError(id + " missing /AP /N");
                    try (var view = new PDDocument()) {
                        var page = new PDPage();
                        view.addPage(page);
                        try (var content = new PDPageContentStream(view, page)) {
                            content.drawForm(normal);
                        }
                        String label = new PDFTextStripper().getText(view).strip();
                        if (!args[3].equals(label)) {
                            throw new AssertionError(id + " expected " + args[3] + ", found " + label);
                        }
                    }
                }
                System.out.println(args[i] + " verified /V and " + count + " normal appearances");
            }
        }
    }
}
