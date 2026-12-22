package p {
  CONFIG::debug
  public class A {
    CONFIG::debug public function f():void {}
    CONFIG::release public function f():void {}
    [Meta]
    CONFIG::release public var m:int;
    public function g():void { var x = CONFIG::debug ? 1 : 2; }
  }
}
