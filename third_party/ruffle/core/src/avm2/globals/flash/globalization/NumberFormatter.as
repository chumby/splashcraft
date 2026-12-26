package flash.globalization {
    [API("667")]
    public final class NumberFormatter {
        // SplashCraft: formats and reads; the locales are in LocaleData.
        private static const NEGATIVE:Array = ["(#)", "-#", "- #", "#-", "# -"];

        private var _locale:LocaleData;
        private var _requested:String;
        private var _text:NumberText;
        private var _negativeNumberFormat:uint = 1;

        public function NumberFormatter(requestedLocaleIDName:String) {
            this._locale = new LocaleData(requestedLocaleIDName);
            this._requested = LocaleData.tidy(requestedLocaleIDName);
            this._text = new NumberText(
                this._locale.decimal, this._locale.group, 3, false, this._locale.status
            );
        }

        public function get actualLocaleIDName():String {
            return this._locale.name;
        }

        public function get requestedLocaleIDName():String {
            return this._requested;
        }

        public static function getAvailableLocaleIDNames():Vector.<String> {
            return LocaleData.names();
        }

        public function get lastOperationStatus():String {
            return this._text.status;
        }

        public function get decimalSeparator():String {
            return this._text.decimalSeparator;
        }

        public function set decimalSeparator(value:String):void {
            if (value == null) {
                Error.throwError(TypeError, 2007, "decimalSeparator");
            }
            this._text.decimalSeparator = value;
            this._text.status = LastOperationStatus.NO_ERROR;
        }

        public function get groupingSeparator():String {
            return this._text.groupingSeparator;
        }

        public function set groupingSeparator(value:String):void {
            if (value == null) {
                Error.throwError(TypeError, 2007, "groupingSeparator");
            }
            this._text.groupingSeparator = value;
            this._text.status = LastOperationStatus.NO_ERROR;
        }

        public function get negativeSymbol():String {
            return this._text.negativeSymbol;
        }

        public function set negativeSymbol(value:String):void {
            if (value == null) {
                Error.throwError(TypeError, 2007, "negativeSymbol");
            }
            this._text.negativeSymbol = value;
            this._text.status = LastOperationStatus.NO_ERROR;
        }

        public function get leadingZero():Boolean {
            return this._text.leadingZero;
        }

        public function set leadingZero(value:Boolean):void {
            this._text.leadingZero = value;
            this._text.status = LastOperationStatus.NO_ERROR;
        }

        public function get trailingZeros():Boolean {
            return this._text.trailingZeros;
        }

        public function set trailingZeros(value:Boolean):void {
            this._text.trailingZeros = value;
            this._text.status = LastOperationStatus.NO_ERROR;
        }

        public function get useGrouping():Boolean {
            return this._text.useGrouping;
        }

        public function set useGrouping(value:Boolean):void {
            this._text.useGrouping = value;
            this._text.status = LastOperationStatus.NO_ERROR;
        }

        public function get digitsType():uint {
            return this._text.digitsType;
        }

        public function set digitsType(value:uint):void {
            this._text.digitsType = value;
            this._text.status = LastOperationStatus.NO_ERROR;
        }

        public function get fractionalDigits():int {
            return this._text.fractionalDigits;
        }

        public function set fractionalDigits(value:int):void {
            this._text.setFractionalDigits(value);
        }

        public function get groupingPattern():String {
            return this._text.groupingPattern;
        }

        public function set groupingPattern(value:String):void {
            this._text.setGroupingPattern(value);
        }

        public function get negativeNumberFormat():uint {
            return this._negativeNumberFormat;
        }

        public function set negativeNumberFormat(value:uint):void {
            if (value <= 4) {
                this._negativeNumberFormat = value;
                this._text.status = LastOperationStatus.NO_ERROR;
            } else {
                this._text.status = LastOperationStatus.INVALID_ATTR_VALUE;
            }
        }

        public function formatInt(value:int):String {
            return formatNumber(value);
        }

        public function formatUint(value:uint):String {
            return formatNumber(value);
        }

        public function formatNumber(value:Number):String {
            var text:String = this._text.format(value);
            if (!(value < 0)) {
                return text;
            }
            var symbol:String = this._text.negativeSymbol;
            return NEGATIVE[this._negativeNumberFormat].replace(/[-#]/g, function(c:String, ...rest):String {
                return c == "#" ? text : symbol;
            });
        }

        // The first number in a text, wherever it is.
        public function parse(parseString:String):NumberParseResult {
            if (parseString == null) {
                Error.throwError(TypeError, 2007, "parseString");
            }
            if (parseString == "") {
                this._text.status = LastOperationStatus.ILLEGAL_ARGUMENT_ERROR;
                return new NumberParseResult();
            }
            var start:int = 0;
            while (start < parseString.length && !/\d/.test(parseString.charAt(start)) &&
                    isNaN(this._text.read(parseString.charAt(start)))) {
                start++;
            }
            if (start == parseString.length) {
                this._text.status = LastOperationStatus.PARSE_ERROR;
                return new NumberParseResult();
            }
            if (start > 0 && parseString.charAt(start - 1) == this._text.decimalSeparator) {
                start--;
            }
            var end:int = start;
            var points:int = 0;
            while (end < parseString.length && this._text.isPart(parseString.charAt(end))) {
                if (parseString.charAt(end) == this._text.decimalSeparator && ++points > 1) {
                    break;
                }
                end++;
            }
            var value:Number = this._text.read(parseString.substring(start, end));
            var before:String = parseString.substr(0, start).replace(/\s+$/, "");
            var symbol:String = this._text.negativeSymbol;
            if (symbol != "" && before.length >= symbol.length && before.substr(-symbol.length) == symbol) {
                value = -value;
                start = before.length - symbol.length;
            }
            this._text.status = LastOperationStatus.NO_ERROR;
            return new NumberParseResult(value, start, end);
        }

        public function parseNumber(parseString:String):Number {
            var result:NumberParseResult = parse(parseString);
            if (this._text.status != LastOperationStatus.NO_ERROR) {
                return NaN;
            }
            var around:String = parseString.substr(0, result.startIndex) + parseString.substr(result.endIndex);
            if (/\S/.test(around)) {
                this._text.status = LastOperationStatus.PARSE_ERROR;
                return NaN;
            }
            return result.value;
        }
    }
}
