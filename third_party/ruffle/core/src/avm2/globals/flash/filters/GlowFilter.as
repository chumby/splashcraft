package flash.filters {
    // SplashCraft: the values are kept as the real player keeps them; see BitmapFilter.
    public final class GlowFilter extends BitmapFilter {
        [Ruffle(NativeAccessible)]
        private var _alpha:Number;

        public function get alpha():Number {
            return this._alpha;
        }

        public function set alpha(value:Number):void {
            this._alpha = unit(value);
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

        public function GlowFilter(
            color:uint = 0xFF0000,
            alpha:Number = 1.0,
            blurX:Number = 6.0,
            blurY:Number = 6.0,
            strength:Number = 2,
            quality:int = 1,
            inner:Boolean = false,
            knockout:Boolean = false
        ) {
            this.color = color;
            this.alpha = alpha;
            this.blurX = blurX;
            this.blurY = blurY;
            this.strength = strength;
            this.quality = quality;
            this.inner = inner;
            this.knockout = knockout;
        }

        override public function clone():BitmapFilter {
            return new GlowFilter(
                this.color,
                this.alpha,
                this.blurX,
                this.blurY,
                this.strength,
                this.quality,
                this.inner,
                this.knockout
            );
        }
    }
}
