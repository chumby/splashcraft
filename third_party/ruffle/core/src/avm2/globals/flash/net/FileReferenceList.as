package flash.net {
    import flash.events.EventDispatcher;

    public class FileReferenceList extends EventDispatcher {
        [Ruffle(NativeAccessible)]
        private var _fileList:Array;

        public function FileReferenceList() {
        }

        public function get fileList():Array {
            return this._fileList;
        }

        // SplashCraft: several files, each a FileReference (the selection sets `_fileList`).
        public function browse(typeFilter:Array = null):Boolean {
            return this.browseInternal(typeFilter);
        }

        private native function browseInternal(typeFilter:Array):Boolean;
    }
}
