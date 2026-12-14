Option Explicit
Dim d,j,f,i,names,actions,root,y
root=CreateObject("Scripting.FileSystemObject").GetAbsolutePathName(".") & "\"
Set d=CreateObject("AcroExch.PDDoc")
If Not d.Open(root & "mixed_choice.pdf") Then WScript.Quit 1
Set j=d.GetJSObject
names=Array("qty","amount","rate","total")
actions=Array("", "event.value = Number(this.getField('qty').value) * 10;", "event.value = Number(this.getField('amount').value) >= 20 ? 'HIGH' : 'LOW';", "event.value = Number(this.getField('amount').value) + (this.getField('rate').value === 'HIGH' ? 5 : 1);")
For Each i In names
 j.removeField i
Next
WScript.Echo j.numFields
For i=0 To 3
 y=192-38*i
 If i=2 Then
  Set f=j.addField(names(i),"combobox",0,Array(210,y,350,y-26))
  f.setItems Array("LOW","HIGH")
  f.editable=True
 Else
  Set f=j.addField(names(i),"text",0,Array(210,y,350,y-26))
 End If
 WScript.Echo f.name
Next
For i=1 To 3
 Set f=j.getField(names(i))
 f.readonly=True
 f.setAction "Calculate",actions(i)
Next
Set f=j.getField("qty")
f.value="1"
j.calculateNow
WScript.Echo j.getField("total").value
WScript.Echo d.Save(1,root & "adobe_reference.pdf")
d.Close
