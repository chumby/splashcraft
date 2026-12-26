package flash.ui {
    import flash.net.URLRequest;
    import flash.display.NativeMenu;

    public final class ContextMenu extends NativeMenu {
        [Ruffle(NativeAccessible)]
        private var _customItems:Array;

        private var _clipboardMenu:Boolean;

        [Ruffle(NativeAccessible)]
        private var _builtInItems:ContextMenuBuiltInItems = new ContextMenuBuiltInItems();

        private var _clipboardItems:ContextMenuClipboardItems = new ContextMenuClipboardItems();

        public function ContextMenu() {
            super();
            this.customItems = new Array();
        }

        public function get customItems():Array {
            return this._customItems;
        }

        public function set customItems(value:Array):void {
            this._customItems = value;
        }

        public function hideBuiltInItems():void {
            if (this._builtInItems) {
                this._builtInItems.forwardAndBack = false;
                this._builtInItems.loop = false;
                this._builtInItems.play = false;
                this._builtInItems.print = false;
                this._builtInItems.quality = false;
                this._builtInItems.rewind = false;
                this._builtInItems.save = false;
                this._builtInItems.zoom = false;
            }
        }

        public function get builtInItems():ContextMenuBuiltInItems {
            return this._builtInItems;
        }

        public function set builtInItems(value:ContextMenuBuiltInItems):void {
            this._builtInItems = value;
        }

        public function get clipboardItems():ContextMenuClipboardItems {
            return this._clipboardItems;
        }

        public function set clipboardItems(value:ContextMenuClipboardItems):void {
            this._clipboardItems = value;
        }

        public function get clipboardMenu():Boolean {
            return this._clipboardMenu;
        }

        public function set clipboardMenu(value:Boolean):void {
            this._clipboardMenu = value;
        }

        // SplashCraft: kept only.
        private var _link:URLRequest;

        [API("667")]
        public function get link():URLRequest {
            return this._link;
        }

        [API("667")]
        public function set link(value:URLRequest):void {
            this._link = value;
        }

        // SplashCraft: with copies of the items, as in the legacy player.
        public function clone():ContextMenu {
            var menu:ContextMenu = new ContextMenu();
            for each (var item:ContextMenuItem in this._customItems) {
                menu._customItems.push(item.clone());
            }
            menu._builtInItems = this._builtInItems.clone();
            menu._clipboardItems = this._clipboardItems.clone();
            menu._clipboardMenu = this._clipboardMenu;
            menu._link = this._link;
            return menu;
        }

        public static function get isSupported():Boolean {
            return true;
        }
    }
}
