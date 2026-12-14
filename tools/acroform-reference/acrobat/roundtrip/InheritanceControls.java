import java.io.File;
import java.util.List;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.cos.COSDictionary;

// Isolate how a viewer reads inherited attributes. No change to Krilla output.
class InheritanceControls {
    public static void main(String[] args) throws Exception {
        for (String mode : List.of("rewrite", "typed", "explicit", "noMetadata", "noMapping")) {
            try (var doc = Loader.loadPDF(new File("inheritance_A4.pdf"))) {
                var catalog = doc.getDocumentCatalog();
                var form = catalog.getAcroForm(null);
                var first = form.getField("order.section.first").getCOSObject();
                var section = (COSDictionary) first.getDictionaryObject(COSName.PARENT);
                var root = (COSDictionary) section.getDictionaryObject(COSName.PARENT);
                if (mode.equals("noMetadata")) catalog.setMetadata(null);
                if (mode.equals("noMapping")) root.removeItem(COSName.TM);
                if (mode.equals("typed")) first.setItem(COSName.FT, COSName.TX);
                if (mode.equals("explicit")) {
                    for (String key : List.of("FT","V","DV","MaxLen","Ff","DA","Q")) {
                        var k = COSName.getPDFName(key);
                        first.setItem(k, (section.containsKey(k) ? section : root).getItem(k));
                    }
                }
                doc.save("control-" + mode + ".pdf");
            }
        }
    }
}
