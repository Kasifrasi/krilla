import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.pdmodel.PDPage;

// Neutral two-page US Letter document without form fields or actions.
class Blank {
    public static void main(String[] args) throws Exception {
        try (var doc = new PDDocument()) {
            doc.addPage(new PDPage());
            doc.addPage(new PDPage());
            doc.save("blank.pdf");
        }
    }
}
