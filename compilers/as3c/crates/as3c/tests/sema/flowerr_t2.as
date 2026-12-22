package {
  public interface I { function m():void; function n():int; var v:int; private function pm():void; static function sm():void; }
  public interface J extends I { function m():void {} }
  public class C implements I, I, Object { public function m():void {} }
  public class D extends I {}
  public final class E {}
  public class F extends E {}
  public class G extends G2 {} public class G2 extends G {}
  public class H {} public class H {}
  class Nested { class Inner {} }
  dynamic final interface K {}
}
