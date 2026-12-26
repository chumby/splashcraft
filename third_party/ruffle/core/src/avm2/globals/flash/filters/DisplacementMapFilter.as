package flash.filters {
    import flash.display.BitmapData;
    import flash.geom.Point;

    // SplashCraft: the values are kept as the real player keeps them; see BitmapFilter.
    public final class DisplacementMapFilter extends BitmapFilter {
        [Ruffle(NativeAccessible)]
        private var _alpha:Number;

        public function get alpha():Number {
            return this._alpha;
        }

        public function set alpha(value:Number):void {
            this._alpha = unit(value);
        }

        [Ruffle(NativeAccessible)]
        private var _color:uint;

        public function get color():uint {
            return this._color;
        }

        public function set color(value:uint):void {
            this._color = value & 0xFFFFFF;
        }

        [Ruffle(NativeAccessible)]
        private var _componentX:uint;

        public function get componentX():uint {
            return this._componentX;
        }

        public function set componentX(value:uint):void {
            this._componentX = value;
        }

        [Ruffle(NativeAccessible)]
        private var _componentY:uint;

        public function get componentY():uint {
            return this._componentY;
        }

        public function set componentY(value:uint):void {
            this._componentY = value;
        }

        [Ruffle(NativeAccessible)]
        private var _scaleX:Number;

        public function get scaleX():Number {
            return this._scaleX;
        }

        public function set scaleX(value:Number):void {
            this._scaleX = shift(value);
        }

        [Ruffle(NativeAccessible)]
        private var _scaleY:Number;

        public function get scaleY():Number {
            return this._scaleY;
        }

        public function set scaleY(value:Number):void {
            this._scaleY = shift(value);
        }

        [Ruffle(NativeAccessible)]
        private var _mapBitmap:BitmapData;

        [Ruffle(NativeAccessible)]
        private var _mapPoint:Point = new Point();

        [Ruffle(NativeAccessible)]
        private var _mode:String;

        public function get mapBitmap():BitmapData {
            return this._mapBitmap ? this._mapBitmap.clone() : null;
        }

        public function set mapBitmap(value:BitmapData):void {
            check(value, "mapBitmap");
            this._mapBitmap = value;
        }

        public function get mapPoint():Point {
            return this._mapPoint.clone();
        }

        public function set mapPoint(value:Point):void {
            check(value, "mapPoint");
            this._mapPoint = new Point(int(value.x), int(value.y));
        }

        public function get mode():String {
            return this._mode;
        }

        public function set mode(value:String):void {
            check(value, "mode");
            if (["wrap", "clamp", "ignore", "color"].AS3::indexOf(value) < 0) {
                throw new ArgumentError("Error #2008: Parameter mode must be one of the accepted values.", 2008);
            }
            this._mode = value;
        }

        public function DisplacementMapFilter(
            mapBitmap:BitmapData = null,
            mapPoint:Point = null,
            componentX:uint = 0,
            componentY:uint = 0,
            scaleX:Number = 0.0,
            scaleY:Number = 0.0,
            mode:String = "wrap",
            color:uint = 0,
            alpha:Number = 0.0
        ) {
            if (mapBitmap != null) this.mapBitmap = mapBitmap;
            if (mapPoint != null) this.mapPoint = mapPoint;
            this.componentX = componentX;
            this.componentY = componentY;
            this.scaleX = scaleX;
            this.scaleY = scaleY;
            this.mode = mode;
            this.color = color;
            this.alpha = alpha;
        }

        override public function clone():BitmapFilter {
            return new DisplacementMapFilter(
                this._mapBitmap,
                this.mapPoint,
                this.componentX,
                this.componentY,
                this.scaleX,
                this.scaleY,
                this.mode,
                this.color,
                this.alpha
            );
        }
    }
}
