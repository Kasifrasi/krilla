import java.io.*;
import java.nio.file.*;
import java.util.*;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.*;

// Independent traversal without PDAcroForm fixups or viewer execution.
class AuditObjects {
    static Set<COSDictionary> identitySet() {
        return Collections.newSetFromMap(new IdentityHashMap<>());
    }
    static void walk(COSArray kids, Set<COSDictionary> nodes, Set<COSDictionary> widgets) {
        if (kids == null) return;
        for (int i = 0; i < kids.size(); i++) {
            COSDictionary kid = (COSDictionary) kids.getObject(i);
            if (!nodes.add(kid)) throw new IllegalStateException("repeated node");
            if (COSName.WIDGET.equals(kid.getCOSName(COSName.SUBTYPE))) widgets.add(kid);
            walk(kid.getCOSArray(COSName.KIDS), nodes, widgets);
        }
    }
    static void annotations(COSDictionary page, Set<COSDictionary> result) {
        COSArray array = page.getCOSArray(COSName.ANNOTS);
        if (array == null) return;
        for (int i=0; i<array.size(); i++) {
            COSDictionary obj = (COSDictionary) array.getObject(i);
            if (COSName.WIDGET.equals(obj.getCOSName(COSName.SUBTYPE)) && !result.add(obj))
                throw new IllegalStateException("repeated page widget");
        }
    }
    static void templates(COSDictionary tree, Set<COSDictionary> result) {
        if (tree == null) return;
        COSArray names = tree.getCOSArray(COSName.NAMES);
        if (names != null) for (int i=1;i<names.size();i+=2)
            annotations((COSDictionary) names.getObject(i), result);
        COSArray kids = tree.getCOSArray(COSName.KIDS);
        if (kids != null) for (int i=0;i<kids.size();i++)
            templates((COSDictionary) kids.getObject(i),result);
    }
    static void require(boolean valid, String message) {
        if (!valid) throw new IllegalStateException(message);
    }

    // The paired fixtures have one widget each. Read the underlying dictionaries
    // directly so an automatic appearance or field repair cannot mask a failure.
    static void checkPair(String section, boolean adobe, boolean pdf20,
                          COSDictionary form, COSDictionary widget) {
        var root = (COSDictionary) form.getCOSArray(COSName.FIELDS).getObject(0);
        switch (section) {
            case "fields" -> {
                require("person".equals(root.getString(COSName.T)), "group name");
                require("Ada".equals(widget.getString(COSName.V)), "nested text value");
            }
            case "buttons" -> {
                // The localized Acrobat on-name can differ from Krilla's /Yes.
                var on = widget.getCOSName(COSName.V);
                require(on != null && !"Off".equals(on.getName()) &&
                        on.equals(widget.getCOSName(COSName.AS)), "checkbox /V and /AS");
            }
            case "text" -> {
                require("Ada".equals(widget.getString(COSName.V)), "plain fallback");
                require((widget.getInt(COSName.FF, 0) & (1 << 25)) != 0, "RichText flag");
                require(widget.containsKey(COSName.RV), "missing /RV");
                if (!adobe) {
                    var xml = widget.getString(COSName.RV);
                    require(xml.contains("xfa:spec=\"" + (pdf20 ? "3.3" : "2.4") + "\""), "XFA grammar");
                    require(xml.contains("xfa:APIVersion") != pdf20, "producer hint");
                }
            }
            case "choices" -> {
                var indices = widget.getCOSArray(COSName.I);
                require("de".equals(widget.getString(COSName.V)) && indices != null &&
                        indices.size() == 1 && indices.getInt(0) == 1, "ambiguous export");
            }
            case "signatures" -> {
                require(COSName.SIG.equals(widget.getCOSName(COSName.FT)) &&
                        !widget.containsKey(COSName.V), "unsigned signature");
                if (!adobe) {
                    var lock = widget.getCOSDictionary(COSName.getPDFName("Lock"));
                    require(lock != null && (pdf20 ? lock.getInt(COSName.P) == 2 :
                            !lock.containsKey(COSName.P)), "signature lock /P");
                }
            }
            case "actions" -> {
                var action = widget.getCOSDictionary(COSName.AA).getCOSDictionary(COSName.D);
                require((adobe ? "JavaScript" : "ResetForm").equals(action.getNameAsString(COSName.S)),
                        "mouse-down action");
                if (adobe) require("this.resetForm();".equals(action.getString(COSName.JS)), "reset script");
            }
            default -> throw new IllegalArgumentException(section);
        }
    }

    public static void main(String[] args) throws Exception {
        int ok=0, failed=0;
        for (String line : Files.readAllLines(Path.of(args[0]))) {
            String[] row=line.split("\\t");
            try (var doc=Loader.loadPDF(new File(row[0]))) {
                var root=doc.getDocumentCatalog().getCOSObject();
                var form=root.getCOSDictionary(COSName.ACRO_FORM);
                var fields=identitySet();
                var nodes=identitySet();
                var pages=identitySet();
                if (form!=null) walk(form.getCOSArray(COSName.FIELDS), nodes, fields);
                for (var page : doc.getPages()) annotations(page.getCOSObject(), pages);
                var names=root.getCOSDictionary(COSName.NAMES);
                if (names!=null) templates(names.getCOSDictionary(COSName.getPDFName("Templates")),pages);
                if (!fields.equals(pages) || fields.size()!=Integer.parseInt(row[1]) || nodes.size()!=Integer.parseInt(row[2]))
                    throw new IllegalStateException("field widgets="+fields.size()+" page widgets="+pages.size()+" nodes="+nodes.size());
                if (row.length == 6) {
                    require(Float.compare(doc.getVersion(), Float.parseFloat(row[3])) == 0, "version");
                    if (!row[4].equals("-")) {
                        require(fields.size() == 1, "expected one widget");
                        checkPair(row[4], row[5].equals("adobe"), row[3].equals("2.0"),
                                  form, fields.iterator().next());
                    }
                    System.out.println("PASS\t" + row[0]);
                }
                ok++;
            } catch (Exception e) {
                System.out.println(row[0]+" "+e);
                failed++;
            }
        }
        System.out.println("matched="+ok+" failed="+failed);
        if(failed>0) System.exit(1);
    }
}
