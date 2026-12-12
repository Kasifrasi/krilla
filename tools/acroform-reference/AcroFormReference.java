import java.nio.file.Path;
import java.util.List;
import org.apache.pdfbox.Loader;
import org.apache.pdfbox.pdmodel.PDPageContentStream;
import org.apache.pdfbox.pdmodel.interactive.form.ScriptingHandler;
import org.apache.pdfbox.text.PDFTextStripper;
import org.apache.pdfbox.cos.COSArray;
import org.apache.pdfbox.cos.COSName;
import org.apache.pdfbox.cos.COSObject;
import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.pdmodel.PDPage;
import org.apache.pdfbox.pdmodel.PDResources;
import org.apache.pdfbox.pdmodel.common.PDRectangle;
import org.apache.pdfbox.pdmodel.font.PDType1Font;
import org.apache.pdfbox.pdmodel.font.Standard14Fonts;
import org.apache.pdfbox.pdmodel.interactive.action.PDActionJavaScript;
import org.apache.pdfbox.pdmodel.interactive.action.PDAnnotationAdditionalActions;
import org.apache.pdfbox.pdmodel.interactive.action.PDFormFieldAdditionalActions;
import org.apache.pdfbox.pdmodel.interactive.annotation.PDAnnotationWidget;
import org.apache.pdfbox.pdmodel.interactive.form.PDAcroForm;
import org.apache.pdfbox.pdmodel.interactive.form.PDTextField;

class AcroFormReference {
    private static final String VALIDATE = "event.rc = /^\\d+$/.test(event.value);";
    private static final String SUBTOTAL =
            "event.value = Number(this.getField('quantity').value) * 2;";
    private static final String TOTAL =
            "event.value = Number(this.getField('subtotal').value) + 1;";

    public static void main(String[] args) throws Exception {
        if (args.length != 2 || !List.of("generate", "generate-split", "verify", "verify-auto", "verify-mixed", "verify-document").contains(args[0])) {
            throw new IllegalArgumentException("Usage: AcroFormReference.java generate|generate-split|verify|verify-auto|verify-mixed|verify-document FILE.pdf");
        }
        Path output = Path.of(args[1]);
        if (args[0].equals("verify-mixed")) {
            try (PDDocument document = Loader.loadPDF(output.toFile())) {
                PDAcroForm form = document.getDocumentCatalog().getAcroForm(null);
                var mixed = (PDTextField) form.getField("mixed");
                requireScript(mixed.getActions().getF(), "// Größe (🦀)\r\nevent.value = '[' + event.value + ']';");
                require(mixed.getWidgets().size() == 3, "three widgets");
                verifyAppearance(mixed, "5", "[5]", "[5]", "custom");
                System.out.println("Verified mixed appearances and Unicode script in " + output);
            }
            return;
        }
        if (args[0].equals("verify-auto")) {
            try (PDDocument document = Loader.loadPDF(output.toFile())) {
                PDAcroForm form = document.getDocumentCatalog().getAcroForm(null);
                require(form != null && !form.getNeedAppearances(), "self-contained AcroForm");
                var total = (PDTextField) form.getField("costs.total");
                require(total != null && total.isReadOnly(), "read-only costs.total");
                require(total.getWidgets().size() == 2, "two widgets");
                verifyAppearance(total, "5", "[5]");
                for (int i = 0; i < 2; i++) {
                    var widget = total.getWidgets().get(i);
                    require(document.getPage(i).equals(widget.getPage()), "direct page reference " + i);
                    var box = widget.getNormalAppearanceStream().getBBox();
                    require(box.getWidth() == (i == 0 ? 120 : 68) && box.getHeight() == 24, "widget bounds");
                    require(document.getPage(i).getAnnotations().get(0).getCOSObject() == widget.getCOSObject(),
                            "widget on page " + i);
                }
                System.out.println("Verified both automatic appearances in " + output);
            }
            return;
        }
        if (args[0].startsWith("generate")) {
            generate(output, args[0].equals("generate-split"));
        }
        verify(output, args[0].equals("verify-document"));
    }

    private static void generate(Path output, boolean separateWidgets) throws Exception {
        try (PDDocument document = new PDDocument()) {
            PDPage page = new PDPage();
            document.addPage(page);
            PDAcroForm form = new PDAcroForm(document);
            document.getDocumentCatalog().setAcroForm(form);
            PDResources resources = new PDResources();
            resources.put(COSName.HELV, new PDType1Font(Standard14Fonts.FontName.HELVETICA));
            form.setDefaultResources(resources);
            form.setDefaultAppearance("/Helv 12 Tf 0 g");

            PDTextField quantity = addField(form, page, "quantity", 700, "2", separateWidgets);
            PDTextField total = addField(form, page, "total", 620, "5", separateWidgets);
            PDTextField subtotal = addField(form, page, "subtotal", 660, "4", separateWidgets);
            subtotal.setReadOnly(true);
            total.setReadOnly(true);

            var widget = quantity.getWidgets().get(0);
            var widgetActions = new PDAnnotationAdditionalActions();
            widgetActions.setFo(new PDActionJavaScript("var focused = true;"));
            widget.setActions(widgetActions);
            var fieldActions = new PDFormFieldAdditionalActions();
            fieldActions.setK(new PDActionJavaScript("event.rc = true;"));
            fieldActions.setV(new PDActionJavaScript(VALIDATE));
            if (separateWidgets) {
                quantity.setActions(fieldActions);
            } else {
                quantity.getActions().getCOSObject().addAll(fieldActions.getCOSObject());
            }

            var subtotalActions = new PDFormFieldAdditionalActions();
            subtotalActions.setC(new PDActionJavaScript(SUBTOTAL));
            subtotal.setActions(subtotalActions);
            var totalActions = new PDFormFieldAdditionalActions();
            totalActions.setC(new PDActionJavaScript(TOTAL));
            totalActions.setF(new PDActionJavaScript("event.value = '[' + event.value + ']';"));
            total.setActions(totalActions);
            form.setCalcOrder(List.of(subtotal, total));
            // The fixture supplies a deterministic formatter, not a script engine.
            form.setScriptingHandler(new ScriptingHandler() {
                public String format(PDActionJavaScript action, String value) {
                    requireScript(action, "event.value = '[' + event.value + ']';");
                    return "[" + value + "]";
                }
                public String keyboard(PDActionJavaScript action, String value) { return value; }
                public boolean validate(PDActionJavaScript action, String value) { return true; }
                public String calculate(PDActionJavaScript action, String value) { return value; }
            });
            form.refreshAppearances(List.of(total));
            document.save(output.toFile());
        }
    }

    private static void verify(Path output, boolean shared) throws Exception {
        try (PDDocument document = Loader.loadPDF(output.toFile())) {
            PDAcroForm form = document.getDocumentCatalog().getAcroForm(null); // Disable PDFBox fixups.
            require(form != null && !form.getNeedAppearances(), "self-contained AcroForm");
            var quantity = (PDTextField) form.getField("quantity");
            var subtotal = form.getField("subtotal");
            var total = form.getField("total");
            verifyAppearance(quantity, "2", "2");
            verifyAppearance((PDTextField) subtotal, "4", "4");
            verifyAppearance((PDTextField) total, "5", "[5]");
            require(!quantity.isReadOnly() && subtotal.isReadOnly() && total.isReadOnly(), "field flags");
            var fieldActions = quantity.getActions();
            var widgetActions = quantity.getWidgets().get(0).getActions();
            require(fieldActions != null, "quantity field /AA");
            require(widgetActions != null, "quantity widget /AA");
            requireScript(widgetActions.getFo(), "var focused = true;");
            requireScript(fieldActions.getK(), shared
                    ? "event.rc = event.willCommit || /^\\d*$/.test(event.change);" : "event.rc = true;");
            requireScript(fieldActions.getV(), VALIDATE);
            if (shared) {
                var catalog = document.getDocumentCatalog();
                var scripts = catalog.getNames().getJavaScript().getNames();
                require(List.copyOf(scripts.keySet()).equals(List.of("01-double", "02-Gebühr")), "script names");
                requireScript(scripts.get("01-double"), "function twice(x) { return Number(x) * 2; }");
                requireScript(scripts.get("02-Gebühr"), "function addFee(x) { return Number(x) + 1; }");
                requireScript(catalog.getOpenAction(), "this.calculateNow();");
                requireScript(subtotal.getActions().getC(), "event.value = twice(this.getField('quantity').value);");
                requireScript(total.getActions().getC(), "event.value = addFee(this.getField('subtotal').value);");
            } else {
                requireScript(subtotal.getActions().getC(), SUBTOTAL);
                requireScript(total.getActions().getC(), TOTAL);
            }
            requireScript(total.getActions().getF(), "event.value = '[' + event.value + ']';");

            COSArray order = form.getCOSObject().getCOSArray(COSName.CO);
            require(order.size() == 2, "/CO length");
            require(order.get(0) instanceof COSObject && order.get(1) instanceof COSObject,
                    "/CO entries must be indirect");
            require(order.getObject(0) == subtotal.getCOSObject(), "first /CO field");
            require(order.getObject(1) == total.getCOSObject(), "second /CO field");
            System.out.println("Verified /V, /AP text, /AA and /CO in " + output);
        }
    }

    // Extract the stored normal stream in isolation so a reader cannot
    // regenerate the field from /V and hide a stale or missing appearance.
    private static void verifyAppearance(PDTextField field, String raw, String... displays) throws Exception {
        String name = field.getFullyQualifiedName();
        require(raw.equals(field.getCOSObject().getString(COSName.V)), name + " /V");
        require(!field.getWidgets().isEmpty(), name + " widgets");
        int index = 0;
        for (var widget : field.getWidgets()) {
            String display = displays.length == 1 ? displays[0] : displays[index++];
            var normal = widget.getNormalAppearanceStream();
            require(normal != null, name + " /AP /N");
            var box = normal.getBBox();
            require(box != null && box.getWidth() > 0 && box.getHeight() > 0, name + " /BBox");
            require(normal.getResources() != null, name + " /Resources");
            try (var isolated = new PDDocument()) {
                var page = new PDPage(box);
                isolated.addPage(page);
                try (var content = new PDPageContentStream(isolated, page)) {
                    content.drawForm(normal);
                }
                String actual = new PDFTextStripper().getText(isolated).strip();
                require(display.equals(actual), name + " expected " + display + ", got " + actual);
            }
        }
    }

    private static PDTextField addField(
            PDAcroForm form, PDPage page, String name, int y, String value,
            boolean separateWidgets) throws Exception {
        var field = new PDTextField(form);
        field.setPartialName(name);
        form.getFields().add(field);
        PDAnnotationWidget widget;
        if (separateWidgets) {
            widget = new PDAnnotationWidget();
            field.setWidgets(List.of(widget));
        } else {
            widget = field.getWidgets().get(0);
        }
        widget.setPage(page);
        widget.setRectangle(new PDRectangle(72, y, 100, 24));
        page.getAnnotations().add(widget);
        field.setValue(value);
        return field;
    }

    private static void requireScript(Object action, String expected) {
        require(action instanceof PDActionJavaScript js && expected.equals(js.getAction()),
                "JavaScript action: " + expected);
    }

    private static void require(boolean valid, String description) {
        if (!valid) {
            throw new IllegalStateException(description);
        }
    }
}
