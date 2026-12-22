var a:int = 1, b:String, c:Number = 2;
const k:int = 3;
const k2:String;
if (a > 0) {
  var inIf:int = 4;
  function fInIf():void {}
}
for (var i:int = 0; i < 2; i++) { var inFor:Boolean = true; }
while (false) { var inWhile:int; }
try { var inTry:int = 5; } catch (e:Error) { var inCatch:int; } finally { var inFin:int; }
switch (a) { case 1: var inCase:int = 1; break; }
with (this) { var inWith:int; }
trace(a, b, c, k, i, inIf, inFor);

