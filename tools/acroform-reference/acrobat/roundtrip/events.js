// Acrobat Pro console. Run on a fresh two-page Letter document.
function events(doc, check) {
    if (doc.numPages != 2 || doc.numFields != 0) throw Error("Need two empty pages");
    function text(name, y, start, reset) {
        var f = doc.addField(name, "text", 0, [48,y,220,y-26]);
        f.defaultValue = String(reset);
        f.value = String(start);
        return f;
    }
    function calc(name, y, expression) {
        var f = text(name, y, 0, 0);
        f.readonly = true;
        f.setAction("Calculate", "event.value = " + expression + ";");
        return f;
    }
    var a = text("items.a",740,5,2);
    doc.addField("items.a","text",1,[48,740,220,714]);
    var b = text("items.b",700,7,3);
    var fee = text("fee",660,11,1);
    var copy = calc("copy",620,"this.getField('items.a').value");
    var sum = calc("sumReset",580,"Number(this.getField('items.a').value)+Number(this.getField('items.b').value)+Number(this.getField('fee').value)");
    function state(id, expected) {
        check("RESET-01."+id,[a.value,b.value,fee.value,copy.value,sum.value].join("/"),expected);
        check("RESET-01."+id+".second",doc.getField("items.a.1").value,expected.split("/")[0]);
    }
    doc.calculateNow();
    state("initial","5/7/11/5/23");
    doc.getField("items.a.1").value = 9;
    state("edit","9/7/11/9/27");
    doc.resetForm(["items"]);
    state("group","2/3/11/2/16");
    doc.resetForm();
    state("all","2/3/1/2/6");
    var qty = text("units",520,2,2);
    var sub = calc("subtotal",480,"Number(this.getField('units').value)*2");
    var result = calc("formatted",440,"Number(this.getField('subtotal').value)+1");
    result.setAction("Format","event.value = '[' + event.value + ']';");
    qty.value = 3;
    check("FORMAT-01.subtotal",sub.value,6);
    check("FORMAT-01.raw",result.value,7);
}
events(this, function(id,a,b){console.println(id+" "+(String(a)===String(b)?"PASS":"FAIL")+" actual="+a+" expected="+b);});
