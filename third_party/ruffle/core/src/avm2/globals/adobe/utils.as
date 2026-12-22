package adobe.utils {
    // Flash authoring's bridge from a Window SWF panel (or a Flash IDE dialog) to the
    // JavaScript API: runs `name` as JSFL in the host and returns its result. Outside an
    // authoring host it does nothing and returns an empty string.
    public native function MMExecute(name:String):String;

    // Ends a Flash authoring command's XMLUI session; nothing outside the authoring host.
    public function MMEndCommand(endStatus:Boolean, notifyString:String):void {
    }
}
