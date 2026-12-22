package r {
  public namespace myns = "http://x";
  public class M {
    myns var a:int;
    myns function f():void {}
    myns public function g():void {}
    myns otherns function h():void {}
    use namespace myns;
    function M(x:int, ...rest) { var arguments:int; }
    public function get gs():int { return 0 }
    public function set gs(v:int):void {}
    public function set gs(v:int):void {}
    internal function i():void {}
    protected static function ps():void {}
    protected function pi():void {}
    function getset():void { function get inner() {} }
    static protected var spv:int;
    const c1:int = 1;
    static const c2:int = 2;
    prototype var pv:int;
    intrinsic function intr():void;
  }
  class Sub extends M { override protected function pi():void {} override myns function f():void {} override function i():void {} function M() {} }
}
