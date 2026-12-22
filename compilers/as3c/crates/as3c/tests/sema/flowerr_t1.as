package p {
  public class A {
    public function f():void {}
    public final function g():void {}
    public function get x():int { return 1 }
    public static function s():void {}
    public function A() {}
    protected var pv:int;
    private var priv:int;
  }
}
package p {
  public class B extends A {
    public function f():void {}
    override public function g():void {}
    override public function h():void {}
    override public function get x():int { return 2 }
    public function f():void {}
    public var f2:int; public var f2:int;
    static var sv:int;
    virtual var vv:int;
    native function nf():void;
    function noBody():void;
    public function B() { super(); super(); }
    static function st() { this.x; }
    public function get B():int { return 0 }
  }
}
