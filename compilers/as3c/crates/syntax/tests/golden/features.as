package foo {
  import flash.display.Sprite;
  public class A extends Sprite {
    private var x:int = 3, y:Vector.<int> = new <int>[1,2];
    public function A() { super(); var o = {a:1, "b":2}; trace(x + y[0] * 2 - (o.a as int)); }
    public function get z():Number { return x is int ? 1.5e3 : -0x1F; }
    static const R:RegExp = /ab+c/gi;
    function f(...rest):void { for each (var q in rest) { if (q) continue; else break; } for (var i:int=0;i<3;i++) {} }
    function g():XML { var n:XML = <a b="1" c={x}>t{x}<d/></a>; return n.(@b == "1")..d[0]; }
  }
}
