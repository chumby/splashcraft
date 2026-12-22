var a:int = 3;
var s:String = "x" + a;
function f(x:int):int { return x * 2; }
trace(f(a), s);
if (a > 2) trace("big"); else trace("small");
for (var i:int = 0; i < 3; i++) a += i;
