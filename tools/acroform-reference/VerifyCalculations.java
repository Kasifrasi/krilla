import java.io.File;
import java.util.List;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.cos.COSObject;
import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.pdmodel.PDPage;
import org.apache.pdfbox.pdmodel.PDPageContentStream;
import org.apache.pdfbox.pdmodel.interactive.annotation.PDAnnotationWidget;
import org.apache.pdfbox.text.PDFTextStripper;

/** Read the original field dictionaries and single-line appearances without fixing them. */
class VerifyCalculations {
    static void check(boolean ok, String context) {
        if (!ok) throw new AssertionError(context);
    }

    static String label(PDAnnotationWidget widget) throws Exception {
        var normal = widget.getNormalAppearanceStream();
        check(normal != null, "Missing normal appearance");
        try (var view = new PDDocument()) {
            var page = new PDPage();
            view.addPage(page);
            try (var content = new PDPageContentStream(view, page)) {
                content.drawForm(normal);
            }
            return new PDFTextStripper().getText(view).strip();
        }
    }

    static void verify(String path, List<String> names, List<String> values,
                       String formattedSum, List<String> order) throws Exception {
        try (var doc = Loader.loadPDF(new File(path))) {
            var form = doc.getDocumentCatalog().getAcroForm(null);
            boolean reset = names.contains("rows.a");
            // Reset controls include a group plus five buttons at the root.
            check(form.getFields().size() == (reset ? 9 : names.size()), "Field count in " + path);
            for (int i = 0; i < names.size(); i++) {
                String name = names.get(i);
                var field = form.getField(name);
                String value = field.getCOSObject().getString(COSName.V);
                check(values.get(i).equals(value), path + " /V " + name + " = " + value);
                String expected = name.equals(reset ? "total" : "sum") ? formattedSum : value;
                var widgets = field.getWidgets();
                check(widgets.size() == (name.equals("rows.a") ? 2 : 1), name);
                for (var widget : widgets) {
                    String text = label(widget);
                    check(expected.equals(text), path + " /AP " + name + " = " + text);
                }
            }
            var co = form.getCOSObject().getCOSArray(COSName.CO);
            check(co.size() == order.size(), "Wrong order size");
            for (int i = 0; i < order.size(); i++) {
                var field = form.getField(order.get(i)).getCOSObject();
                check(co.get(i) instanceof COSObject && co.getObject(i) == field, "Wrong /CO at " + i);
                var action = field.getCOSDictionary(COSName.AA).getCOSDictionary(COSName.C);
                check("JavaScript".equals(action.getNameAsString(COSName.S)), "Missing /C script");
            }
            System.out.println("Verified /V, /AP and /CO in " + path);
        }
    }

    public static void main(String[] args) throws Exception {
        if (args.length == 3 && args[0].equals("--reset")) {
            var names = List.of("rows.a", "rows.b", "fee", "copy", "total");
            var order = List.of("copy", "total");
            verify(args[1], names, List.of("5", "7", "11", "5", "23"), "23.00", order);
            verify(args[2], names, List.of("2", "3", "1", "2", "6"), "6.00", order);
            return;
        }
        if (args.length != 4) throw new IllegalArgumentException("Expected mixed and numeric original/save pairs");
        var mixed = List.of("qty", "amount", "rate", "total");
        var chain = mixed.subList(1, 4);
        verify(args[0], mixed, List.of("1", "10", "LOW", "11"), null, chain);
        verify(args[1], mixed, List.of("3", "30", "HIGH", "35"), null, chain);
        var numeric = List.of("left", "right", "sum", "product", "mean", "minimum", "maximum");
        var aggregates = numeric.subList(2, 7);
        verify(args[2], numeric, List.of("2", "4", "6", "8", "3", "2", "4"), "6,00 €", aggregates);
        verify(args[3], numeric, List.of("5.25", "4", "9.25", "21", "4.625", "4", "5.25"), "9,25 €", aggregates);
    }
}
