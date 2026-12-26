package flash.external {
    [Ruffle(Abstract)]
    public final class ExternalInterface {
        // SplashCraft: whether errors go to and from the page; kept only.
        public static var marshallExceptions:Boolean = false;

        public static native function get available():Boolean;

        public static native function addCallback(functionName:String, closure:Function):void;

        public static native function call(functionName:String, ...arguments):*;

        public static native function get objectID():String;
    }
}
