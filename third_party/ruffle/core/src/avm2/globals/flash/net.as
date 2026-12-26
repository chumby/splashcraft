package flash.net {
    import __ruffle__.stub_method;

    import flash.net.URLRequest;

    public native function navigateToURL(request:URLRequest, window:String = null):void;

    public native function registerClassAlias(name:String, object:Class):void;
    public native function getClassByAlias(name:String):Class;

    public function sendToURL(request:URLRequest):void {
        // SplashCraft: loads it, and drops the answer and any fault.
        if (request == null) {
            throw new TypeError("Error #2007: Parameter request must be non-null.", 2007);
        }
        var loader:URLLoader = new URLLoader();
        var ignore:Function = function(event:*):void {};
        loader.addEventListener("ioError", ignore);
        loader.addEventListener("securityError", ignore);
        loader.load(request);
    }
}
