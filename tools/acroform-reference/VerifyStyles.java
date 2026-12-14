import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.regex.Pattern;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.pdmodel.interactive.form.PDAcroForm;
import org.apache.pdfbox.pdmodel.interactive.form.PDTextField;

/** Compare Krilla's saved drawing sizes with independent PDFBox regeneration. */
class VerifyStyles {
    private static final Pattern TF = Pattern.compile("/\\S+\\s+([0-9.]+)\\s+Tf\\b");

    static double size(PDAcroForm form, String name, int index) throws Exception {
        var field = (PDTextField) form.getField(name);
        var da = TF.matcher(field.getDefaultAppearance());
        if (!da.find() || Double.parseDouble(da.group(1)) != (name.equals("cost") ? 9.5 : 0)) {
            throw new AssertionError(name + " editing size");
        }
        var ap = field.getWidgets().get(index).getNormalAppearanceStream();
        try (var stream = ap.getContents()) {
            var tf = TF.matcher(new String(stream.readAllBytes(), StandardCharsets.ISO_8859_1));
            if (!tf.find()) throw new AssertionError(name + " missing font");
            return Double.parseDouble(tf.group(1));
        }
    }

    public static void main(String[] args) throws Exception {
        try (var doc = Loader.loadPDF(new File(args[0]))) {
            var form = doc.getDocumentCatalog().getAcroForm(null);
            String[] names = {"code", "code", "notes", "cost"};
            int[] indices = {0, 1, 0, 0};
            double[] before = new double[names.length];
            for (int i = 0; i < names.length; i++) {
                before[i] = size(form, names[i], indices[i]);
            }
            form.refreshAppearances();
            for (int i = 0; i < names.length; i++) {
                double after = size(form, names[i], indices[i]);
                System.out.println(names[i] + "[" + indices[i] + "] " + before[i] + " -> " + after);
                if (before[i] <= 0 || Math.abs(before[i] - after) > 0.1) {
                    throw new AssertionError("Unexpected drawing size for " + names[i]);
                }
            }
        }
    }
}
