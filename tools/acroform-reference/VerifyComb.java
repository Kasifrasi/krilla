import java.io.File;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.pdmodel.interactive.form.PDTextField;
import org.apache.pdfbox.rendering.PDFRenderer;

/** Inspect the original field objects before independently rendering the page. */
class VerifyComb {
    public static void main(String[] args) throws Exception {
        try (var doc = Loader.loadPDF(new File(args[0]))) {
            var form = doc.getDocumentCatalog().getAcroForm(null);
            if (form == null || form.getNeedAppearances()) {
                throw new AssertionError("Expected self-contained appearances");
            }
            var password = (PDTextField) form.getField("password");
            var dict = password.getCOSObject();
            if (!password.isPassword() || dict.containsKey(COSName.V)
                    || dict.containsKey(COSName.DV)) {
                throw new AssertionError("Password must start empty");
            }
            int[] first = {0, 1, 3};
            for (int row = 0; row < first.length; row++) {
                var field = (PDTextField) form.getField("code" + row);
                if (!field.isComb() || field.getMaxLen() != 6 || field.getQ() != row
                        || !"A\u0308fi".equals(field.getValue())
                        || field.getWidgets().get(0).getNormalAppearanceStream() == null) {
                    throw new AssertionError("Invalid comb field " + row);
                }
            }
            // Sample each 30 pt cell at 144 dpi. Ignore antialiasing at the edges.
            var image = new PDFRenderer(doc).renderImageWithDPI(0, 144);
            for (int row = 0; row <= first.length; row++) {
                for (int cell = 0; cell < 6; cell++) {
                    int ink = 0;
                    for (int y = 24; y < 64; y++) {
                        for (int x = 24; x < 76; x++) {
                            if ((image.getRGB(x + 60 * cell, y + 64 * row) & 255) < 160) ink++;
                        }
                    }
                    boolean expected = row < first.length
                            && cell >= first[row] && cell < first[row] + 3;
                    if ((ink > 0) != expected) {
                        throw new AssertionError("Unexpected ink at row " + row + ", cell " + cell);
                    }
                }
            }
            System.out.println("Verified comb positions and empty password in " + args[0]);
        }
    }
}
