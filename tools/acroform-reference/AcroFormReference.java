import java.nio.file.Path;
import java.util.List;
import org.apache.pdfbox.Loader;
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
        if (args.length != 2 || !List.of("generate", "generate-split", "verify").contains(args[0])) {
            throw new IllegalArgumentException("Usage: AcroFormReference.java generate|generate-split|verify FILE.pdf");
        }
        Path output = Path.of(args[1]);
        if (!args[0].equals("verify")) {
            generate(output, args[0].equals("generate-split"));
        }
        verify(output);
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
            document.save(output.toFile());
        }
    }

    private static void verify(Path output) throws Exception {
        try (PDDocument document = Loader.loadPDF(output.toFile())) {
            PDAcroForm form = document.getDocumentCatalog().getAcroForm();
            var quantity = (PDTextField) form.getField("quantity");
            var subtotal = form.getField("subtotal");
            var total = form.getField("total");
            var fieldActions = quantity.getActions();
            var widgetActions = quantity.getWidgets().get(0).getActions();
            require(fieldActions != null, "quantity field /AA");
            require(widgetActions != null, "quantity widget /AA");
            requireScript(widgetActions.getFo(), "var focused = true;");
            requireScript(fieldActions.getK(), "event.rc = true;");
            requireScript(fieldActions.getV(), VALIDATE);
            requireScript(subtotal.getActions().getC(), SUBTOTAL);
            requireScript(total.getActions().getC(), TOTAL);
            requireScript(total.getActions().getF(), "event.value = '[' + event.value + ']';");

            COSArray order = form.getCOSObject().getCOSArray(COSName.CO);
            require(order.size() == 2, "/CO length");
            require(order.get(0) instanceof COSObject && order.get(1) instanceof COSObject,
                    "/CO entries must be indirect");
            require(order.getObject(0) == subtotal.getCOSObject(), "first /CO field");
            require(order.getObject(1) == total.getCOSObject(), "second /CO field");
            System.out.println("Verified /AA and /CO in " + output);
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
