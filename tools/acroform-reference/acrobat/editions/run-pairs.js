// Windows Script Host. Only fresh synthetic pages produced by suite.py.
var fs = new ActiveXObject("Scripting.FileSystemObject");
var root = fs.GetAbsolutePathName(".") + "\\";
var src = fs.OpenTextFile(fs.GetParentFolderName(WScript.ScriptFullName) + "\\paired.js");
var code = src.ReadAll();
src.Close();
var failed = 0;
for (var i = 0; i < WScript.Arguments.length; i++) {
    var section = WScript.Arguments(i);
    if (!/^(fields|buttons|choices|text|actions|signatures)$/.test(section)) throw Error("Invalid section");
    var d = new ActiveXObject("AcroExch.PDDoc");
    if (!d.Open(root + "blank-" + section + ".pdf")) throw Error("Open failed");
    try {
        var j = d.GetJSObject();
        if (j.app.viewerType !== "Exchange-Pro") throw Error("Acrobat Pro required");
        var body = "(function(doc){" + code + "\ntry { KrillaPair(doc,'" + section +
            "'); doc.info.Subject='OK'; } catch(e) { doc.info.Subject='ERROR '+e; }})(this);";
        j.addScript("BuildPair", body);
        j.removeScript("BuildPair");
        if (String(j.info.Subject) !== "OK") throw Error(String(j.info.Subject));
        j.info.Subject = "";
        if (!d.Save(1, root + "pair-" + section + ".pdf")) throw Error("Save failed");
        WScript.Echo(section, j.app.viewerVersion, "PASS");
    } catch (e) {
        WScript.Echo(section, e.message);
        failed++;
    } finally { d.Close(); }
}
WScript.Quit(failed ? 1 : 0);
