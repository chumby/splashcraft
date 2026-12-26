package flash.filters {
    // SplashCraft: the values are kept as the real player keeps them; see BitmapFilter.
    public final class GradientBevelFilter extends BitmapFilter {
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

        [Ruffle(NativeAccessible)]
        private var _type:String;

        public function get type():String {
            return this._type;
        }

        public function set type(value:String):void {
            this._type = side(value);
        }

        // NOTE if reordering these fields, make sure to use the same order in
        // GradientGlowFilter; filter code assumes the slot layouts are identical

        [Ruffle(NativeAccessible)]
        private var _alphas:Array = [];

        [Ruffle(NativeAccessible)]
        private var _colors:Array = [];

        [Ruffle(NativeAccessible)]
        private var _ratios:Array = [];

        // All the opacities and places set so far: with fewer colours the rest are kept.
        private var allAlphas:Array = [];
        private var allRatios:Array = [];

        public function get alphas():Array {
            return this._alphas.AS3::concat();
        }

        public function set alphas(value:Array):void {
            check(value, "alphas Array");
            for (var i:int = 0; i < this._colors.length; i++) {
                this.allAlphas[i] = i < value.length ? unit(value[i]) : 1;
            }
            this.fit(this._colors.length);
        }

        public function get colors():Array {
            return this._colors.AS3::concat();
        }

        public function set colors(value:Array):void {
            check(value, "colors Array");
            this._colors = [];
            for (var i:int = 0; i < value.length && i < 16; i++) {
                this._colors[i] = uint(value[i]) & 0xFFFFFF;
            }
            this.fit(this._colors.length);
        }

        public function get ratios():Array {
            return this._ratios.AS3::concat();
        }

        public function set ratios(value:Array):void {
            check(value, "ratios Array");
            var count:int = Math.min(value.length, this._colors.length);
            for (var i:int = 0; i < count; i++) {
                this.allRatios[i] = blur(value[i]);
            }
            this.fit(count);
        }

        private function fit(count:int):void {
            this._colors.length = count;
            this._alphas = [];
            this._ratios = [];
            for (var i:int = 0; i < count; i++) {
                this._alphas[i] = this.allAlphas[i] = Number(this.allAlphas[i] || 0);
                this._ratios[i] = this.allRatios[i] = Number(this.allRatios[i] || 0);
            }
        }

        public function GradientBevelFilter(
            distance:Number = 4.0,
            angle:Number = 45,
            colors:Array = null,
            alphas:Array = null,
            ratios:Array = null,
            blurX:Number = 4.0,
            blurY:Number = 4.0,
            strength:Number = 1,
            quality:int = 1,
            type:String = "inner",
            knockout:Boolean = false
        ) {
            this.distance = distance;
            this.angle = angle;
            if (colors != null) this.colors = colors;
            if (alphas != null) this.alphas = alphas;
            if (ratios != null) this.ratios = ratios;
            this.blurX = blurX;
            this.blurY = blurY;
            this.strength = strength;
            this.quality = quality;
            this.type = type;
            this.knockout = knockout;
        }

        override public function clone():BitmapFilter {
            return new GradientBevelFilter(
                this.distance,
                this.angle,
                this.colors,
                this.alphas,
                this.ratios,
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
