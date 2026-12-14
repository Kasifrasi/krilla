// Second pass for the fresh synthetic Acrobat models only.
var fs = new ActiveXObject("Scripting.FileSystemObject");
var root = fs.GetAbsolutePathName(".")+"\\", rows = fs.OpenTextFile(root+"models.tsv"), failed=0;
function fill(doc) {
    for(var i=0;i<doc.numFields;i++){
        var f=doc.getField(doc.getNthFieldName(i));
        switch(f.type){
            case "text": f.value="ABC"; break;
            case "listbox": case "combobox": f.setItems(["ABC","DEF"]); f.currentValueIndices=0; break;
            case "button": f.buttonSetCaption("ABC"); break;
            case "checkbox": case "radiobutton": f.checkThisBox(0,true); break;
        }
    }
}
while(!rows.AtEndOfStream){
    var a=rows.ReadLine().split("\t"),key=a[0];
    if(!/^[a-f0-9]{16}$/.test(key)) throw Error("Unexpected filename");
    var d = new ActiveXObject("AcroExch.PDDoc");
    if(!d.Open(root+"adobe-"+key+".pdf")) throw Error("Open "+key);
    try {
        var j=d.GetJSObject();
        j.addScript("Populate","("+String(fill)+")(this);");
        j.removeScript("Populate");
        if(!d.Save(1,root+"filled-"+key+".pdf")) throw Error("Save failed");
        WScript.Echo(key,j.numFields,"PASS");
    } catch(e) {WScript.Echo(key,e.message);failed++;}
    finally {d.Close();}
}
WScript.Quit(failed?1:0);
