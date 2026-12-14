// PDFBox parses independent fixtures from actions.py. No viewer or JavaScript execution.
import java.nio.file.*;
import java.util.*;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.cos.*;
import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.pdmodel.fdf.*;
import org.apache.pdfbox.pdmodel.interactive.form.*;

class FdfProbe {
    static void emit(String key, Object value) {
        System.out.println(key + "\t" + value);
    }

    static PDTextField text(PDAcroForm form, String name) {
        var f = new PDTextField(form);
        f.setPartialName(name);
        f.setFieldFlags(1);
        f.getWidgets().get(0).setAnnotationFlags(4);
        f.getWidgets().get(0).setRectangle(new org.apache.pdfbox.pdmodel.common.PDRectangle(128, 24));
        form.getFields().add(f);
        return f;
    }

    static void importData(Path dir, boolean xml) throws Exception {
        try (var source = xml ? Loader.loadXFDF(dir.resolve("values.xfdf").toFile())
                              : Loader.loadFDF(dir.resolve("values.fdf").toFile());
             var target = new PDDocument()) {
            var form = new PDAcroForm(target);
            target.getDocumentCatalog().setAcroForm(form);
            var resources = new org.apache.pdfbox.pdmodel.PDResources();
            resources.put(COSName.getPDFName("Helv"), new org.apache.pdfbox.pdmodel.font.PDType1Font(
                org.apache.pdfbox.pdmodel.font.Standard14Fonts.FontName.HELVETICA));
            form.setDefaultResources(resources);
            form.setDefaultAppearance("/Helv 12 Tf 0 g");
            form.setNeedAppearances(true);
            var first = text(form, "customer");
            var untouched = text(form, "other");
            untouched.setValue("unchanged");
            var replace = text(form, "replace");
            var bits = text(form, "bits");
            var clear = text(form, "clear");
            form.importFDF(source);
            emit(xml ? "xmlValue" : "value", first.getValueAsString());
            emit(xml ? "xmlOther" : "other", untouched.getValueAsString());
            if (!xml) {
                for (var field : List.of(replace, bits, clear)) {
                    emit(field.getPartialName() + "Field", field.getFieldFlags());
                    emit(field.getPartialName() + "Widget", field.getWidgets().get(0).getAnnotationFlags());
                }
                try (var exported = form.exportFDF()) {
                    exported.save(dir.resolve("roundtrip.fdf").toFile());
                }
                try (var saved = Loader.loadFDF(dir.resolve("roundtrip.fdf").toFile())) {
                    var value = saved.getCatalog().getFDF().getFields().stream()
                        .filter(f -> "customer".equals(f.getPartialFieldName())).findFirst().orElseThrow();
                    emit("roundtrip", value.getValue());
                }
            }
        }
    }

    static void inspectData(Path dir) throws Exception {
        try (var doc = Loader.loadFDF(dir.resolve("data.fdf").toFile())) {
            var dictionary = doc.getCatalog().getFDF();
            emit("version", doc.getCatalog().getVersion());
            emit("file", dictionary.getFile().getFile());
            var ids = dictionary.getID();
            emit("ids", ids.getString(0) + "," + ids.getString(1));
            emit("root", dictionary.getFields().size());
            emit("status", dictionary.getStatus());
            emit("noPages", dictionary.getPages() == null);
            emit("target", dictionary.getTarget());
            var annot = dictionary.getAnnotations().get(0);
            emit("annotation", annot.getContents());
            emit("page", annot.getPage());
            emit("subtype", annot.getCOSObject().getNameAsString(COSName.SUBTYPE));
            var group = dictionary.getFields().get(0);
            var kids = group.getKids();
            emit("group", group.getPartialFieldName());
            emit("children", kids.get(0).getPartialFieldName() + "," + kids.get(1).getPartialFieldName());
            emit("plain", kids.get(0).getValue());
            emit("unicode", kids.get(1).getValue());
            emit("rich", kids.get(0).getRichText().contains("Ada"));
            var button = dictionary.getFields().get(1);
            var ap = button.getAppearanceDictionary();
            emit("states", ap.getNormalAppearance().isStream() && ap.getRolloverAppearance().isStream()
                           && ap.getDownAppearance().isStream());
            emit("activation", button.getAction().getSubType());
            var mouseDown = button.getAdditionalActions().getCOSObject().getCOSDictionary(COSName.D);
            emit("mouseDown", mouseDown.getNameAsString(COSName.N));
            var fit = button.getIconFit();
            emit("scale", fit.getScaleOption());
            emit("fit", fit.getScaleType());
            var allocation = fit.getFractionalSpaceToAllocate();
            emit("alignment", allocation.getMin() + "," + allocation.getMax());
            emit("bounds", fit.shouldScaleToFitAnnotation());
            var opt = dictionary.getFields().get(2).getCOSObject().getCOSArray(COSName.OPT);
            emit("options", opt.getString(0) + "," + opt.getString(1));
            var reference = dictionary.getFields().get(3).getCOSObject().getCOSDictionary(COSName.getPDFName("APRef"));
            emit("appearancePage", reference.getCOSDictionary(COSName.N).getString(COSName.NAME));
            emit("embedded", dictionary.getEmbeddedFDFs().get(0).getFile());
        }
    }

    static void inspectPages(Path dir) throws Exception {
        try (var doc = Loader.loadFDF(dir.resolve("pages.fdf").toFile())) {
            var d = doc.getCatalog().getFDF();
            emit("pages", d.getPages().size());
            emit("onlyPages", d.getStatus() == null && d.getFields() == null);
            var page = d.getPages().get(0);
            emit("info", page.getPageInfo() != null);
            var templates = page.getTemplates();
            emit("templateCount", templates.size());
            var first = templates.get(0);
            emit("sheet", first.getTemplateReference().getName());
            emit("linked", first.getTemplateReference().getFileSpecification() == null);
            emit("templateField", first.getFields().get(0).getPartialFieldName());
            emit("renameDefault", first.shouldRename());
            var second = templates.get(1);
            emit("renameFalse", second.shouldRename());
            emit("external", second.getTemplateReference().getFileSpecification().getFile());
        }
    }

    static void inspectStatic(Path dir) throws Exception {
        try (var doc = Loader.loadPDF(dir.resolve("static-check.pdf").toFile())) {
            var catalog = doc.getDocumentCatalog();
            var page = doc.getPage(0);
            emit("staticVersion", doc.getVersion());
            emit("staticNoForm", !catalog.getCOSObject().containsKey(COSName.ACRO_FORM)
                && page.getAnnotations().isEmpty());
            var root = catalog.getStructureTreeRoot();
            var document = (COSDictionary)root.getCOSObject().getDictionaryObject(COSName.K);
            var form = document.getCOSDictionary(COSName.K);
            var attr = form.getCOSDictionary(COSName.A);
            emit("printField", form.getNameAsString(COSName.S) + "/" +
                attr.getNameAsString(COSName.O) + "/" + attr.getNameAsString(COSName.getPDFName("Role")));
            var tree = root.getCOSObject().getCOSDictionary(COSName.PARENT_TREE);
            var nums = tree.getCOSArray(COSName.NUMS);
            var parents = (COSArray)nums.getObject(1);
            var mcid = form.getInt(COSName.K);
            var content = new String(page.getContents().readAllBytes(), java.nio.charset.StandardCharsets.US_ASCII);
            emit("mcid", page.getStructParents() == nums.getInt(0) && parents.getObject(mcid) == form
                && content.contains("/MCID " + mcid + " ") && content.contains("16 16 re S"));
        }
    }

    public static void main(String[] args) throws Exception {
        Path dir = Path.of(args[0]);
        importData(dir, false);
        importData(dir, true);
        inspectData(dir);
        inspectPages(dir);
        inspectStatic(dir);
    }
}
