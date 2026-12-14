// Windows Script Host. suite.py provides a new working directory and test PDFs.
var fs = new ActiveXObject("Scripting.FileSystemObject");
var root = fs.GetAbsolutePathName(".") + "\\";
var src = fs.GetParentFolderName(WScript.ScriptFullName) + "\\";
function read(file) {
    var f = fs.OpenTextFile(src + file);
    var result = f.ReadAll();
    f.Close();
    return result;
}
var topic = WScript.Arguments(0), edition = WScript.Arguments(1);
if (!/^(formatting|conflicts|controls|fields|signatures|actions)$/.test(topic) || !/^(1\.7|2\.0)$/.test(edition))
    throw Error("Bad case");
var d = new ActiveXObject("AcroExch.PDDoc");
if (!d.Open(root + topic + "-input.pdf")) throw Error("Open failed");
try {
    var j = d.GetJSObject();
    if (j.app.viewerType !== "Exchange-Pro") throw Error("Acrobat Pro required");
    var script = read("bridge.js").replace("/* SUITE */",
        function(){return read(topic + ".js") + "\nsuite = " + topic + ";";});
    j.addScript("CoverageRun", "(function(){" + script + "\nrunCoverage(this, null, '" + edition + "');}).call(this);");
    var result = String(j.info.Subject);
    j.removeScript("CoverageRun");
    j.info.Subject = "";
    if (result.indexOf("coverage|") !== 0) throw Error("No result from " + topic);
    WScript.Echo("Acrobat " + j.app.viewerVersion);
    var lines = result.split("|");
    for (var i = 1; i < lines.length; i++) WScript.Echo(lines[i]);
    if (!d.Save(1, root + topic + ".pdf")) throw Error("Save failed");
} finally { d.Close(); }
