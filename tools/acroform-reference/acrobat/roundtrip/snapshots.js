function printable(v) { return String(v).replace(/[^\x20-\x7e]/g,function(c){return "\\u"+("0000"+c.charCodeAt(0).toString(16)).slice(-4);}); }
// WSH adapter. Only run against fresh synthetic PDFs from this checkout.
var fs = new ActiveXObject("Scripting.FileSystemObject");
var source = fs.GetAbsolutePathName(WScript.Arguments.Unnamed(0)) + "\\";
var root = fs.GetAbsolutePathName(".") + "\\";
var failures = 0, checks = 0;
function check(id, actual, expected) {
    var ok = String(actual) === String(expected);
    WScript.Echo(id, ok ? "PASS" : "FAIL", printable(actual), printable(expected));
    checks++;
    if (!ok) failures++;
}
function test(name, fn, reopen) {
    var path = root + name + ".pdf";
    fs.CopyFile(source + name + ".pdf",path,false);
    function inspect(file, perform, save) {
        var d = new ActiveXObject("AcroExch.PDDoc");
        if (!d.Open(file)) throw Error("Cannot open "+file);
        try {
            var j=d.GetJSObject();
            function f(key) {
                var field=j.getField(key);
                if (!field) {
                    var names=[];
                    for (var n=0;n<j.numFields;n++) names.push(j.getNthFieldName(n));
                    throw Error("missing "+key+" in "+names.join(","));
                }
                return field;
            }
            function values(map) {
                for (var key in map) check(name+"."+key, f(key).value, map[key]);
            }
            perform(j,f,values);
            if(save && !d.Save(1,root+name+"_edited.pdf")) throw Error("Save failed");
        } finally { d.Close(); }
    }
    try {
        inspect(path,fn,!!reopen);
        if(reopen) inspect(root+name+"_edited.pdf",reopen,false);
    } catch(e) { failures++; WScript.Echo("ERROR",name,e.message); }
}
function fontSaved(j,f,values) {values({first:"ABC\u00c4\u00d6\u00df\u20ac",second:123});}
function editFont(j,f,values) {
    values({first:123,second:123});
    j.addScript("KrillaEdit","this.getField('first').value='ABC\\u00c4\\u00d6\\u00df\\u20ac';");
    j.removeScript("KrillaEdit");
    fontSaved(j,f,values);
}
test("embedded_font_pdf17",editFont,fontSaved);
test("embedded_font_pdf20",editFont,fontSaved);
test("inheritance_A4",function(j,f,v) {
    v({"order.section.first":"shared","order.section.second":"local"});
    check("inherited default",f("order.section.first").defaultValue,"child");
    check("inherited length",f("order.section.first").charLimit,6);
    check("local length",f("order.section.second").charLimit,5);
    check("inherited flag",!!f("order.section.first").readonly,true);
    check("inherited required",!!f("order.section.first").required,true);
    check("inherited alignment",f("order.section.first").alignment,"center");
    check("inherited size",f("order.section.first").textSize,11);
    check("overridden flag",!!f("order.section.second").readonly,false);
});
test("seed_A4",function(j,f,v) {
    var sig=f("approval");
    check("signature",sig.type,"signature");
    check("lock",sig.getLock().action,"All");
    var seed=sig.signatureGetSeedValue();
    check("digest",new VBArray(seed.digestMethod).toArray().join(","),"SHA256");
    check("reasons",new VBArray(seed.reasons).toArray().join(","),"Approved,Reviewed");
});
test("forms_signature",function(j,f){check("empty signature",f("signature_field").type,"signature");});
test("forms_checkbox",function(j,f,v){v({checkbox1:"Yes"}); f("checkbox1").checkThisBox(0,false);v({checkbox1:"Off"});});
test("forms_radio_group",function(j,f,v){v({radio1:"option1"});});
test("forms_push_button",function(j,f){check("button type",f("btn1").type,"button");});
test("automatic_UA1",function(j,f,v){v({amount:5}); check("UA1 amount",f("amount").userName,"Amount");});
test("repeated_UA1",function(j,f,v){v({currency:"EUR"});check("UA1 currency",f("currency").userName,"Currency");});
test("alt_widgets_UA1",function(j,f,v){v({agree:"Yes"});});
test("label_UA2",function(j,f,v){v({amount:5});});
test("auto_comb_password",function(j,f){check("comb",!!f("code0").comb,true);check("password",!!f("password").password,true);});
test("rich_text",function(j,f){check("rich",!!f("notes").richText,true);check("fallback",String(f("notes").value).slice(0,9),"Total: 42");});
test("numeric_actions",function(j,f,v){
    v({left:2,right:4,sum:6});
    f("left").value=3;
    v({left:3,sum:7,product:12,mean:3.5});
    if (WScript.Arguments.Named.Exists("interactive")) {
        f("left").value=101;
        v({left:3,sum:7});
    }
},function(j,f,v){v({left:3,sum:7});});
function reset(j,f,v) {
    v({"rows.a":5,"rows.b":7,fee:11,copy:5,total:23});
    f("rows.a").value=9;
    v({"rows.a":9,copy:9,total:27});
    j.resetForm();
    v({"rows.a":2,"rows.b":3,fee:1,copy:2,total:6});
}
test("reset_controls",reset);
test("reset_controls_separate",reset);
function choice(j,f,v){
    v({"route.origin":"de",end:"France, Spain"});
    f("route.origin").value="es";
    v({start:"Spain",end:"France, Spain",indices:"2 | 0,2"});
    j.addScript("KrillaSelection","this.getField('route.stops').currentValueIndices=[1,2];");
    j.removeScript("KrillaSelection");
    selected(j,f,v);
}
function selected(j,f,v) {
    v({start:"Spain",end:"Germany, Spain",indices:"2 | 1,2"});
    check("selected indices",new VBArray(f("route.stops").currentValueIndices).toArray().join(","),"1,2");
}
test("selection",choice,selected);
test("selection_separate",choice,selected);
function formats(j,f,v) {
    f("amount").value=0.125;
    f("day").value="2028-02-29";
    f("clock").value="00:00";
    v({amount:0.125,day:"2028-02-29",clock:"00:00"});
}
test("input_formats",formats,function(j,f,v){v({amount:0.125,day:"2028-02-29",clock:"00:00"});});
WScript.Echo("TOTAL",checks,"FAILURES",failures);
WScript.Quit(failures?1:0);
