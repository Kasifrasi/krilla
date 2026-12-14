function printable(v) { return String(v).replace(/[^\x20-\x7e]/g,function(c){return "\\u"+("0000"+c.charCodeAt(0).toString(16)).slice(-4);}); }
// Windows Script Host. Run only on a fresh Blank.java output.
var fs = new ActiveXObject("Scripting.FileSystemObject");
var root = fs.GetAbsolutePathName(".")+"\\";
var src = fs.GetParentFolderName(WScript.ScriptFullName)+"\\";
var failed = 0;
function run(name, count, saved) {
    var file = fs.OpenTextFile(src + name + ".js");
    var code = file.ReadAll().split("\n"+name+"(this,")[0];
    file.Close();
    var d = new ActiveXObject("AcroExch.PDDoc");
    if (!d.Open(root+"blank.pdf")) throw Error("Missing blank.pdf");
    try {
        var j = d.GetJSObject();
        WScript.Echo(name,j.app.viewerType,j.app.viewerVersion);
        var body = "(function(doc){var lines=[];try{"+code+"\n"+name+
          "(doc,function(id,a,b){lines.push(id+' '+(String(a)===String(b)?'PASS':'FAIL')+' actual='+a+' expected='+b);});"+
          "}catch(e){lines.push('ERROR '+e+' line '+e.lineNumber);}doc.info.Subject=lines.join('|');})(this);";
        j.addScript("KrillaTest", body);
        var rows = String(j.info.Subject).split("|");
        j.removeScript("KrillaTest");
        j.info.Subject = "";
        if (rows.length !== count) failed++;
        for (var i=0;i<rows.length;i++) {
            WScript.Echo(printable(rows[i]));
            if (rows[i].indexOf(" PASS ")<0) failed++;
        }
        if(!d.Save(1,root+name+"_saved.pdf")) throw Error("Save failed");
    } finally { d.Close(); }
    if(!d.Open(root+name+"_saved.pdf")) throw Error("Reopen failed");
    try {
        var pdf=d.GetJSObject();
        for(var key in saved){
            var v=pdf.getField(key).value;
            var ok=String(v)===String(saved[key]);
            WScript.Echo(name+".reopen."+key,ok?"PASS":"FAIL",printable(v),printable(saved[key]));
            if(!ok) failed++;
        }
    } finally { d.Close(); }
}
run("fields",19,{"kunde.name":"Ada","lieferung.name":"Depot",consent:"Off",country:"DE"});
run("currency",11,{qty:3,amount:30,rate:"HIGH",total:35,q1:3,currency:"MZN",sum:800});
run("events",10,{"items.a":2,"items.b":3,fee:1,copy:2,sumReset:6,units:3,subtotal:6,formatted:7});
run("actions",16,{bounded:3,plusFour:7,percentUS:0.125,percentDE:0.125,calendar:"29.02.2024",clock:"23:59",detail:"Visible"});
run("layout",20,{align0:"ABC",align1:"ABC",align2:"ABC",combCode:"ABCDEF",editFont:"ABC\u00c4\u00d6\u00df\u20ac",rich:"Alpha Beta",quarterTurn:"Rotate"});
run("advanced",36,{"order.section.first":"child","order.section.second":"child","order.outer":"shared",single:"A",together:"A",quantity:8,duplicate:"DE"});
WScript.Quit(failed?1:0);
