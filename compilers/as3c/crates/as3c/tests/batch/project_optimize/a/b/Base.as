package a.b {
    import flash.events.EventDispatcher;
    public class Base extends EventDispatcher {
        protected var value:int;
        public function Base(v:int) { value = v; }
    }
}
