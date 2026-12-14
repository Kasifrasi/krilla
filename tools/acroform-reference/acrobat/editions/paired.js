// Acrobat Pro console. Open a new blank Letter page, select one section
// and run KrillaPair(this, "choices"). Never reuse a populated page.
function KrillaPair(doc, section) {
    if (doc.numFields !== 0 || doc.numPages !== 1) throw Error("Expected one blank page");
    var box = [20, 770, 130, 750], f;
    switch (section) {
    case "fields": // ISO 32000-1 12.7.3 / ISO 32000-2 12.7.4
        f = doc.addField("person.name", "text", 0, box);
        f.value = "Ada";
        break;
    case "buttons": // 12.7.4.2 / 12.7.5.2
        f = doc.addField("agree", "checkbox", 0, box);
        f.checkThisBox(0, true);
        break;
    case "text": // 12.7.4.3 / 12.7.5.3
        f = doc.addField("note", "text", 0, box);
        f.richText = true;
        f.richValue = [{text: "Ada"}];
        break;
    case "choices": // Tables 231 and 234
        f = doc.addField("language", "combobox", 0, box);
        f.setItems([["German", "de"], ["Deutsch", "de"]]);
        f.currentValueIndices = 1;
        break;
    case "signatures": // 12.7.4.5 / 12.7.5.5
        // Intentionally unsigned. Acrobat does not expose Krilla's /Lock/P via addField.
        f = doc.addField("approval", "signature", 0, box);
        break;
    case "actions": // 12.7.5 / 12.7.6
        f = doc.addField("reset", "button", 0, box);
        // Same user intent. Acrobat JS creates a JavaScript action, Krilla a ResetForm action.
        f.setAction("MouseDown", "this.resetForm();");
        break;
    default: throw Error("Unknown section");
    }
    if (!f || doc.numFields !== 1) throw Error("Field creation failed");
}
