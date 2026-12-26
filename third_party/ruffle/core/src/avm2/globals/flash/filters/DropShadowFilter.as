package flash.filters {
    // SplashCraft: the values are kept as the real player keeps them; see BitmapFilter.
    public final class DropShadowFilter extends BitmapFilter {
        [Ruffle(NativeAccessible)]
        private var _alpha:Number;

        public function get alpha():Number {
            return this._alpha;
        }

        public function set alpha(value:Number):void {
            this._alpha = unit(value);
        }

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
        private var _color:uint;

        public function get color():uint {
            return this._color;
        }

        public function set color(value:uint):void {
            this._color = value & 0xFFFFFF;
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
        private var _hideObject:Boolean;

        public function get hideObject():Boolean {
            return this._hideObject;
        }

        public function set hideObject(value:Boolean):void {
            this._hideObject = value;
        }

        [Ruffle(NativeAccessible)]
        private var _inner:Boolean;

        public function get inner():Boolean {
            return this._inner;
        }

        public function set inner(value:Boolean):void {
            this._inner = value;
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
        private var _strength:Number;

        public function get strength():Number {
            return this._strength;
        }

        public function set strength(value:Number):void {
            this._strength = force(value);
        }

        public function DropShadowFilter(
            distance:Number = 4.0,
            angle:Number = 45,
            color:uint = 0,
            alpha:Number = 1.0,
            blurX:Number = 4.0,
            blurY:Number = 4.0,
            strength:Number = 1.0,
            quality:int = 1,
            inner:Boolean = false,
            knockout:Boolean = false,
            hideObject:Boolean = false
        ) {
            this.distance = distance;
            this.angle = angle;
            this.color = color;
            this.alpha = alpha;
            this.blurX = blurX;
            this.blurY = blurY;
            this.strength = strength;
            this.quality = quality;
            this.inner = inner;
            this.knockout = knockout;
            this.hideObject = hideObject;
        }

        override public function clone():BitmapFilter {
            return new DropShadowFilter(
                this.distance,
                this.angle,
                this.color,
                this.alpha,
                this.blurX,
                this.blurY,
                this.strength,
                this.quality,
                this.inner,
                this.knockout,
                this.hideObject
            );
        }
    }
}
