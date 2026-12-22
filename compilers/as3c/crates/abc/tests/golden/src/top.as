var g:int = 7;
const PI2:Number = Math.PI * 2;
function helper(a:*, b:Object = undefined, c:Number = NaN, d:uint = 3, e:Number = -0.5):void {
    var f:Function = function():int { return g++; };
    trace(a, b, c, d, e, f(), typeof a, a as String, a instanceof Array, "k" in b, delete b.k);
}
namespace myns = "http://example.com/ns";
helper(1);
