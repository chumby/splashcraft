package flash.filters {
    // SplashCraft: the values are kept as the real player keeps them; see BitmapFilter.
    public class ConvolutionFilter extends BitmapFilter {
        [Ruffle(NativeAccessible)]
        private var _alpha:Number;

        public function get alpha():Number {
            return this._alpha;
        }

        public function set alpha(value:Number):void {
            this._alpha = unit(value);
        }

        [Ruffle(NativeAccessible)]
        private var _bias:Number;

        public function get bias():Number {
            return this._bias;
        }

        public function set bias(value:Number):void {
            this._bias = value;
        }

        [Ruffle(NativeAccessible)]
        private var _clamp:Boolean;

        public function get clamp():Boolean {
            return this._clamp;
        }

        public function set clamp(value:Boolean):void {
            this._clamp = value;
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
        private var _divisor:Number;

        public function get divisor():Number {
            return this._divisor;
        }

        public function set divisor(value:Number):void {
            this._divisor = value;
        }

        [Ruffle(NativeAccessible)]
        private var _preserveAlpha:Boolean;

        public function get preserveAlpha():Boolean {
            return this._preserveAlpha;
        }

        public function set preserveAlpha(value:Boolean):void {
            this._preserveAlpha = value;
        }

        [Ruffle(NativeAccessible)]
        private var _matrix:Array = [];

        [Ruffle(NativeAccessible)]
        private var _matrixX:Number = 0;

        [Ruffle(NativeAccessible)]
        private var _matrixY:Number = 0;

        public function get matrix():Array {
            return this._matrix.AS3::concat();
        }

        public function set matrix(value:Array):void {
            check(value, "matrix");
            for (var i:int = 0; i < this._matrix.length; i++) {
                this._matrix[i] = i < value.length ? Number(value[i]) : 0;
            }
        }

        public function get matrixX():Number {
            return this._matrixX;
        }

        public function set matrixX(value:Number):void {
            this._matrixX = passes(value);
            this.grow();
        }

        public function get matrixY():Number {
            return this._matrixY;
        }

        public function set matrixY(value:Number):void {
            this._matrixY = passes(value);
            this.grow();
        }

        // It gets longer with the grid, but not shorter.
        private function grow():void {
            while (this._matrix.length < this._matrixX * this._matrixY) {
                this._matrix[this._matrix.length] = 0;
            }
        }

        public function ConvolutionFilter(
            matrixX:Number = 0,
            matrixY:Number = 0,
            matrix:Array = null,
            divisor:Number = 1.0,
            bias:Number = 0.0,
            preserveAlpha:Boolean = true,
            clamp:Boolean = true,
            color:uint = 0,
            alpha:Number = 0.0
        ) {
            this.matrixX = matrixX;
            this.matrixY = matrixY;
            if (matrix != null) this.matrix = matrix;
            this.divisor = divisor;
            this.bias = bias;
            this.preserveAlpha = preserveAlpha;
            this.clamp = clamp;
            this.color = color;
            this.alpha = alpha;
        }

        override public function clone():BitmapFilter {
            return new ConvolutionFilter(
                this.matrixX,
                this.matrixY,
                this.matrix,
                this.divisor,
                this.bias,
                this.preserveAlpha,
                this.clamp,
                this.color,
                this.alpha
            );
        }
    }
}
