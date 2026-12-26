package flash.filters {
    // SplashCraft: the values are kept as the real player keeps them; see BitmapFilter.
    public final class BevelFilter extends BitmapFilter {
        [Ruffle(NativeAccessible)]
        private var _angle:Number;

        public function get angle():Number {
            return this._angle;
        }

        public function set angle(value:Number):void {
            this._angle = value % 360;
        }

        [Ruffle(NativeAccessible)]
        private var _blurX:Number;

        public function get blurX():Number {
            return this._blurX;
        }

        public function set blurX(value:Number):void {
            this._blurX = blur(value);
        }

        [Ruffle(NativeAccessible)]
        private var _blurY:Number;

        public function get blurY():Number {
            return this._blurY;
        }

        public function set blurY(value:Number):void {
            this._blurY = blur(value);
        }

        [Ruffle(NativeAccessible)]
        private var _distance:Number;

        public function get distance():Number {
            return this._distance;
        }

        public function set distance(value:Number):void {
            this._distance = value;
        }

        [Ruffle(NativeAccessible)]
        private var _highlightAlpha:Number;

        public function get highlightAlpha():Number {
            return this._highlightAlpha;
        }

        public function set highlightAlpha(value:Number):void {
            this._highlightAlpha = unit(value);
        }

        [Ruffle(NativeAccessible)]
        private var _highlightColor:uint;

        public function get highlightColor():uint {
            return this._highlightColor;
        }

        public function set highlightColor(value:uint):void {
            this._highlightColor = value & 0xFFFFFF;
        }

        [Ruffle(NativeAccessible)]
        private var _knockout:Boolean;

        public function get knockout():Boolean {
            return this._knockout;
        }

        public function set knockout(value:Boolean):void {
            this._knockout = value;
        }

        [Ruffle(NativeAccessible)]
        private var _quality:int;

        public function get quality():int {
            return this._quality;
        }

        public function set quality(value:int):void {
            this._quality = passes(value);
        }

        [Ruffle(NativeAccessible)]
        private var _shadowAlpha:Number;

        public function get shadowAlpha():Number {
            return this._shadowAlpha;
        }

        public function set shadowAlpha(value:Number):void {
            this._shadowAlpha = unit(value);
        }

        [Ruffle(NativeAccessible)]
        private var _shadowColor:uint;

        public function get shadowColor():uint {
            return this._shadowColor;
        }

        public function set shadowColor(value:uint):void {
            this._shadowColor = value & 0xFFFFFF;
        }

        [Ruffle(NativeAccessible)]
        private var _strength:Number;

        public function get strength():Number {
            return this._strength;
        }

        public function set strength(value:Number):void {
            this._strength = force(value);
        }

        [Ruffle(NativeAccessible)]
        private var _type:String;

        public function get type():String {
            return this._type;
        }

        public function set type(value:String):void {
            this._type = side(value);
        }

        public function BevelFilter(
            distance:Number = 4.0,
            angle:Number = 45,
            highlightColor:uint = 0xFFFFFF,
            highlightAlpha:Number = 1.0,
            shadowColor:uint = 0x000000,
            shadowAlpha:Number = 1.0,
            blurX:Number = 4.0,
            blurY:Number = 4.0,
            strength:Number = 1,
            quality:int = 1,
            type:String = "inner",
            knockout:Boolean = false
        ) {
            this.distance = distance;
            this.angle = angle;
            this.highlightColor = highlightColor;
            this.highlightAlpha = highlightAlpha;
            this.shadowColor = shadowColor;
            this.shadowAlpha = shadowAlpha;
            this.blurX = blurX;
            this.blurY = blurY;
            this.strength = strength;
            this.quality = quality;
            this.type = type;
            this.knockout = knockout;
        }

        override public function clone():BitmapFilter {
            return new BevelFilter(
                this.distance,
                this.angle,
                this.highlightColor,
                this.highlightAlpha,
                this.shadowColor,
                this.shadowAlpha,
                this.blurX,
                this.blurY,
                this.strength,
                this.quality,
                this.type,
                this.knockout
            );
        }
    }
}
