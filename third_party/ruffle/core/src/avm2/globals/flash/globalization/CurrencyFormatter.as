package flash.globalization {
    [API("667")]
    public final class CurrencyFormatter {
        // SplashCraft: formats and reads; the locales are in LocaleData. `$` is the symbol.
        private static const POSITIVE:Array = ["$#", "#$", "$ #", "# $"];
        private static const NEGATIVE:Array = [
            "($#)", "-$#", "$-#", "$#-", "(#$)", "-#$", "#-$", "#$-",
            "-# $", "-$ #", "# $-", "$ #-", "$ -#", "#- $", "($ #)", "(# $)"
        ];

        private var _locale:LocaleData;
        private var _requested:String;
        private var _text:NumberText;
        private var _positiveCurrencyFormat:uint;
        private var _negativeCurrencyFormat:uint;
        private var _currency:String;
        private var _symbol:String;

        public function CurrencyFormatter(requestedLocaleIDName:String) {
            this._locale = new LocaleData(requestedLocaleIDName);
            this._requested = LocaleData.tidy(requestedLocaleIDName);
            this._text = new NumberText(
                this._locale.decimal, this._locale.group, this._locale.currencyDigits, true, this._locale.status
            );
            this._positiveCurrencyFormat = this._locale.positive;
            this._negativeCurrencyFormat = this._locale.negative;
            this._currency = this._locale.currency;
            this._symbol = this._locale.symbol;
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

        public function get positiveCurrencyFormat():uint {
            return this._positiveCurrencyFormat;
        }

        public function set positiveCurrencyFormat(value:uint):void {
            if (value <= 3) {
                this._positiveCurrencyFormat = value;
                this._text.status = LastOperationStatus.NO_ERROR;
            } else {
                this._text.status = LastOperationStatus.INVALID_ATTR_VALUE;
            }
        }

        public function get negativeCurrencyFormat():uint {
            return this._negativeCurrencyFormat;
        }

        public function set negativeCurrencyFormat(value:uint):void {
            if (value <= 15) {
                this._negativeCurrencyFormat = value;
                this._text.status = LastOperationStatus.NO_ERROR;
            } else {
                this._text.status = LastOperationStatus.INVALID_ATTR_VALUE;
            }
        }

        public function get currencyISOCode():String {
            return this._currency;
        }

        public function get currencySymbol():String {
            return this._symbol;
        }

        public function setCurrency(currencyISOCode:String, currencySymbol:String):void {
            if (currencyISOCode == null) {
                Error.throwError(TypeError, 2007, "currencyISOCode");
            }
            if (currencySymbol == null) {
                Error.throwError(TypeError, 2007, "currencySymbol");
            }
            if (!/^[A-Za-z]{3}$/.test(currencyISOCode)) {
                this._text.status = LastOperationStatus.ILLEGAL_ARGUMENT_ERROR;
                return;
            }
            this._currency = currencyISOCode.toUpperCase();
            this._symbol = currencySymbol;
            this._text.status = LastOperationStatus.NO_ERROR;
        }

        public function formattingWithCurrencySymbolIsSafe(requestedISOCode:String):Boolean {
            if (requestedISOCode == null) {
                Error.throwError(TypeError, 2007, "requestedISOCode");
            }
            return requestedISOCode == this._locale.currency;
        }

        public function format(value:Number, withCurrencySymbol:Boolean = false):String {
            var parts:Object = {
                "#": this._text.format(value),
                "$": withCurrencySymbol ? this._symbol : this._currency,
                "-": this._text.negativeSymbol
            };
            var pattern:String = value < 0 ?
                NEGATIVE[this._negativeCurrencyFormat] : POSITIVE[this._positiveCurrencyFormat];
            return pattern.replace(/[-#$]/g, function(c:String, ...rest):String {
                return parts[c];
            });
        }

        public function parse(inputString:String):CurrencyParseResult {
            if (inputString == null) {
                Error.throwError(TypeError, 2007, "inputString");
            }
            var result:CurrencyParseResult = read(inputString, POSITIVE[this._positiveCurrencyFormat], false) ||
                read(inputString, NEGATIVE[this._negativeCurrencyFormat], true);
            this._text.status = result ? LastOperationStatus.NO_ERROR : LastOperationStatus.PARSE_ERROR;
            return result || new CurrencyParseResult();
        }

        // Reads a text that has its parts in the pattern's order; the currency may be missing.
        private function read(input:String, pattern:String, negative:Boolean):CurrencyParseResult {
            var at:int = 0;
            var currency:String = "";
            var value:Number = NaN;
            pattern = pattern.replace(" ", "");
            for (var i:int = 0; i < pattern.length; i++) {
                while (/\s/.test(input.charAt(at))) {
                    at++;
                }
                var start:int = at;
                var c:String = pattern.charAt(i);
                if (c == "#") {
                    while (at < input.length && this._text.isPart(input.charAt(at))) {
                        at++;
                    }
                    value = this._text.read(input.substring(start, at));
                    if (isNaN(value)) {
                        return null;
                    }
                } else if (c == "$") {
                    while (at < input.length && !/[\s()\-]/.test(input.charAt(at)) && !this._text.isPart(input.charAt(at))) {
                        at++;
                    }
                    currency = input.substring(start, at);
                } else {
                    var mark:String = c == "-" ? this._text.negativeSymbol : c;
                    if (input.substr(at, mark.length) != mark) {
                        return null;
                    }
                    at += mark.length;
                }
            }
            return /\S/.test(input.substr(at)) ? null : new CurrencyParseResult(negative ? -value : value, currency);
        }
    }
}
