var root = new ActiveXObject("Scripting.FileSystemObject").GetAbsolutePathName(".")+"\\";
var modes=["inheritance_A4","control-rewrite","control-typed","control-explicit","control-noMetadata","control-noMapping"];
for(var i=0;i<modes.length;i++) {
    var d = new ActiveXObject("AcroExch.PDDoc");
    if(!d.Open(root+modes[i]+".pdf")) throw Error("open failed");
    try {
        var j=d.GetJSObject(), f=j.getField("order.section.first");
        var state=[f.type,f.value,f.defaultValue,f.charLimit,!!f.readonly,!!f.required,f.alignment,f.textSize].join("/");
        WScript.Echo(modes[i],state);
        if(modes[i]==="control-explicit" && state.indexOf("text/shared/child/6/true/true/")!==0) throw Error("explicit control failed");
    } finally { d.Close(); }
}
