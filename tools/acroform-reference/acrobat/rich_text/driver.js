// Windows Script Host. Use background PDDoc instances on fresh test files.
var fs = new ActiveXObject("Scripting.FileSystemObject");
var root = fs.GetAbsolutePathName(".") + "\\";
var src = fs.OpenTextFile(fs.GetParentFolderName(WScript.ScriptFullName) + "\\rich.js");
var code = src.ReadAll();
src.Close();

function capture(input, output, expression) {
    var doc = new ActiveXObject("AcroExch.PDDoc");
    if (!doc.Open(root + input + ".pdf")) throw Error("Open " + input);
    try {
        var js = doc.GetJSObject();
        if (js.app.viewerType !== "Exchange-Pro") throw Error("Acrobat Pro required");
        if (!expression) {
            if (!doc.Save(1, root + output + ".pdf")) throw Error("Save " + output);
            return;
        }
        var body = "(function(doc){" + code + "\ntry {" + expression +
            "} catch(e) {doc.info.Subject='ERROR '+e;}})(this);";
        js.addScript("RichProbe", body);
        js.removeScript("RichProbe");
        var data = String(js.info.Subject);
        if (data.charAt(0) !== "[") throw Error(output + ": " + data);
        var log = fs.CreateTextFile(root + output + ".json", true, true);
        log.Write(data);
        log.Close();
        js.info.Subject = "";
        if (!doc.Save(1, root + output + ".pdf")) throw Error("Save " + output);
        WScript.Echo(output, js.app.viewerVersion);
    } finally { doc.Close(); }
}

capture("blank", "reference", "richReference(doc);doc.info.Subject=JSON.stringify(richProbe(doc,false));");
capture("krilla", "untouched", null);
capture("krilla", "control", "doc.info.Subject='[]';");
capture("krilla", "saved", "doc.info.Subject=JSON.stringify(richProbe(doc,false));");
capture("krilla", "edited", "doc.info.Subject=JSON.stringify(richProbe(doc,true));");
