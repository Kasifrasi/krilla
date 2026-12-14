// Run in the edition runner's fresh model directory using synthetic blank PDFs.
var fs = new ActiveXObject("Scripting.FileSystemObject");
var root = fs.GetAbsolutePathName(".")+"\\";
var rows = fs.OpenTextFile(root+"models.tsv"), failed = 0;
while (!rows.AtEndOfStream) {
    var a=rows.ReadLine().split("\t"), key=a[0];
    if (!/^[a-f0-9]{16}$/.test(key) || !/^(doc\.addField\('[A-Za-z0-9._-]+','[a-z]+',\d+,\[\d+,\d+,\d+,\d+\]\);)+$/.test(a[2])) throw Error("Invalid model");
    var d = new ActiveXObject("AcroExch.PDDoc");
    if (!d.Open(root+key+".pdf")) throw Error("open "+key);
    try {
        var j=d.GetJSObject();
        if(j.numFields!==0 || j.app.viewerType!=="Exchange-Pro") throw Error("Expected blank page and Pro");
        j.addScript("BuildModel","(function(doc){"+a[2]+"})(this);");
        j.removeScript("BuildModel");
        if (j.numFields!=Number(a[1])) throw Error("count "+j.numFields+" expected "+a[1]);
        if(!d.Save(1,root+"adobe-"+key+".pdf")) throw Error("save failed");
        WScript.Echo(key,j.app.viewerVersion,j.numFields,"PASS");
    } catch(e) {WScript.Echo(key,e.message);failed++;}
    finally {d.Close();}
}
WScript.Quit(failed?1:0);
