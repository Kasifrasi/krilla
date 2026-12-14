var root=new ActiveXObject("Scripting.FileSystemObject").GetAbsolutePathName(".")+"\\";
var errors=0;
function check(name,a,b){WScript.Echo(name,String(a),String(a)==String(b)?"PASS":"FAIL expected "+b);if(String(a)!=String(b))errors++;}
function test(name,fn,save){
 var d=new ActiveXObject("AcroExch.PDDoc");
 if(!d.Open(root+name+".pdf")) throw Error(name);
 try{
 var j=d.GetJSObject(); WScript.Echo(name,j.app.viewerType,j.numFields);
 fn(j);
 if(save&&!d.Save(1,root+name+"_saved.pdf"))throw Error("save failed");
 }finally{d.Close();}
}
function mixed(j,expected){
 var a=["qty","amount","rate","total"],v=[];
 for(var i=0;i<4;i++)v.push(j.getField(a[i]).value);
 check("qty/amount/rate/total",v.join("/"),expected);
}
function run(j){
 mixed(j,"1/10/LOW/11");
 var q=j.getField("qty");
 q.value=2; mixed(j,"2/20/HIGH/25");
 q.value=0; mixed(j,"0/0/LOW/1");
 q.value=3; mixed(j,"3/30/HIGH/35");
}
function repeat(j){
 check("currency",j.getField("currency").value,"MZN");
 check("sum",j.getField("sum").value,800);
}
var cases=["mixed_choice","adobe_reference"];
for(var i=0;i<2;i++){
 test(cases[i],run,true);
 test(cases[i]+"_saved",function(j){mixed(j,"3/30/HIGH/35");});
}
test("repeated_choice",function(j){
 check("sum",j.getField("sum").value,780);
 check("currency",j.getField("currency").value,"EUR");
 j.getField("currency").value="MZN";
 j.getField("q1").value=3;
 repeat(j);
},true);
test("repeated_choice_saved",repeat);
WScript.Quit(errors);
