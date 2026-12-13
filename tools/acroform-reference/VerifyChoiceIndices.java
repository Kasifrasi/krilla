import java.io.File;
import java.util.List;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.pdmodel.interactive.form.PDChoice;

// Compare raw option indices and values independently of the scripting engine.
class VerifyChoiceIndices {
    static void check(Object actual, Object expected, String message) {
        if (!expected.equals(actual)) throw new AssertionError(message + " found " + actual);
    }

    public static void main(String[] args) throws Exception {
        if (args.length < 2 || !List.of("initial", "edited").contains(args[0])) {
            throw new IllegalArgumentException("initial|edited selection.pdf ...");
        }
        boolean initial = args[0].equals("initial");
        for (int i = 1; i < args.length; i++) {
            try (var doc = Loader.loadPDF(new File(args[i]))) {
                var form = doc.getDocumentCatalog().getAcroForm(null);
                var origin = (PDChoice) form.getField("route.origin");
                var stops = (PDChoice) form.getField("route.stops");
                var exports = List.of("fr", "de", "es");
                var labels = List.of("France", "Germany", "Spain");
                for (var field : List.of(origin, stops)) {
                    check(field.getOptionsExportValues(), exports, "exports");
                    check(field.getOptionsDisplayValues(), labels, "labels");
                }
                check(origin.getValue(), List.of(initial ? "de" : "es"), "origin /V");
                check(stops.getValue(), List.of(initial ? "fr" : "de", "es"), "stops /V");
                check(stops.getSelectedOptionsIndex(), List.of(initial ? 0 : 1, 2), "stops /I");
                if (origin.getCOSObject().containsKey(COSName.I)) {
                    check(origin.getSelectedOptionsIndex(), List.of(initial ? 1 : 2), "origin /I");
                }
                check(form.getField("indices").getValueAsString(), initial ? "1 | 0,2" : "2 | 1,2", "indices");
                check(form.getField("start").getValueAsString(), initial ? "Germany" : "Spain", "start");
                check(form.getField("end").getValueAsString(), initial ? "France, Spain" : "Germany, Spain", "end");
                System.out.println("Verified paired choices and indices in " + args[i]);
            }
        }
    }
}
