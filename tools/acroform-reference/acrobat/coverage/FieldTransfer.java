// Isolated PDFBox transport control. No submission handler, URL, or user action.
import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;

import org.apache.pdfbox.Loader;
import org.apache.pdfbox.pdmodel.fdf.FDFDocument;
import org.apache.pdfbox.pdmodel.fdf.FDFField;
import org.apache.pdfbox.pdmodel.interactive.form.PDAcroForm;

class FieldTransfer {
    static void report(String key, Object value) {
        System.out.println(key + "\t" + value);
    }

    // PDFBox serializes data, but does not execute a viewer's SubmitForm.
    // Model its two preconditions separately so they cannot be mistaken for
    // observed Acrobat behavior. The selection uses root fields only.
    static List<FDFField> select(PDAcroForm form, List<String> names) throws IOException {
        var result = new ArrayList<FDFField>();
        for (String name : names) {
            var field = form.getField(name);
            if (field.isNoExport()) continue;
            if (field.isRequired() && field.getValueAsString().isEmpty()) {
                throw new IllegalArgumentException("Required: " + name);
            }
            var item = new FDFField();
            item.setPartialFieldName(field.getPartialName());
            item.setValue(field.getValueAsString());
            result.add(item);
        }
        return result;
    }

    public static void main(String[] args) throws IOException {
        try (var source = Loader.loadPDF(new File("fields.pdf"));
             var target = Loader.loadPDF(new File("fields.pdf"));
             var outbound = new FDFDocument()) {
            var from = source.getDocumentCatalog().getAcroForm(null);
            var to = target.getDocumentCatalog().getAcroForm(null);
            var restricted = from.getField("restrictions");
            var excluded = from.getField("right");
            var names = List.of("left", "restrictions", "right");
            report("required-flag", restricted.isRequired());
            report("included-before", select(from, names).size());
            excluded.setNoExport(true);
            report("no-export-bit", excluded.getFieldFlags() & 4);
            restricted.setValue("");
            String block = "passed";
            try {
                select(from, names);
            } catch (IllegalArgumentException ex) {
                block = ex.getMessage();
            }
            report("empty-required", block);
            restricted.setValue("Ready");
            from.getField("left").setValue("Local");
            outbound.getCatalog().getFDF().setFields(select(from, names));
            outbound.save("fields-transfer.fdf");
            try (var received = Loader.loadFDF(new File("fields-transfer.fdf"))) {
                var fields = received.getCatalog().getFDF().getFields();
                report("payload", fields.stream().map(FDFField::getPartialFieldName).toList());
                report("value-before", to.getField("left").getValueAsString());
                to.importFDF(received);
                report("value-after", to.getField("left").getValueAsString());
                report("required-after", to.getField("restrictions").getValueAsString());
                report("excluded-after", to.getField("right").getValueAsString());
                report("unrelated-after", to.getField("invoice.name").getValueAsString());
            }
        }
    }
}
