package flash.filters {
    // SplashCraft: the values are kept as the real player keeps them; see BitmapFilter.
    public final class BlurFilter extends BitmapFilter {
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
        private var _quality:int;

        public function get quality():int {
            return this._quality;
        }

        public function set quality(value:int):void {
            this._quality = passes(value);
        }

        public function BlurFilter(
            blurX:Number = 4.0,
            blurY:Number = 4.0,
            quality:int = 1
        ) {
            this.blurX = blurX;
            this.blurY = blurY;
            this.quality = quality;
        }

        override public function clone():BitmapFilter {
            return new BlurFilter(
                this.blurX,
                this.blurY,
                this.quality
            );
        }
    }
}
