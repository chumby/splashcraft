package flash.globalization {
    // SplashCraft: what NumberFormatter and CurrencyFormatter have in common.
    [API("667")]
    internal final class NumberText {
        internal var status:String;
        internal var decimalSeparator:String;
        internal var groupingSeparator:String;
        internal var negativeSymbol:String = "-";
        internal var groupingPattern:String = "3;*";
        internal var digitsType:uint = NationalDigitsType.EUROPEAN;
        internal var fractionalDigits:int;
        internal var leadingZero:Boolean = true;
        internal var trailingZeros:Boolean;
        internal var useGrouping:Boolean = true;

        public function NumberText(decimal:String, group:String, digits:int, zeros:Boolean, status:String) {
            this.decimalSeparator = decimal;
            this.groupingSeparator = group;
            this.fractionalDigits = digits;
            this.trailingZeros = zeros;
            this.status = status;
        }

        internal function setGroupingPattern(value:String):void {
            if (value == null) {
                Error.throwError(TypeError, 2007, "groupingPattern");
            }
            if (/^[1-9](;[1-9])*(;\*)?$/.test(value)) {
                this.groupingPattern = value;
                this.status = LastOperationStatus.NO_ERROR;
            } else {
                this.status = LastOperationStatus.ILLEGAL_ARGUMENT_ERROR;
            }
        }

        internal function setFractionalDigits(value:int):void {
            if (value >= 0) {
                this.fractionalDigits = value;
                this.status = LastOperationStatus.NO_ERROR;
            } else {
                this.status = LastOperationStatus.ILLEGAL_ARGUMENT_ERROR;
            }
        }

        // The number without its sign.
        internal function format(value:Number):String {
            this.status = LastOperationStatus.NO_ERROR;
            if (isNaN(value)) {
                return "NaN";
            }
            value = Math.abs(value);
            if (value == Infinity) {
                return "\u221E";
            }
            var parts:Array = plain(value, this.fractionalDigits).split(".");
            var whole:String = parts[0];
            var fraction:String = parts.length > 1 ? parts[1] : "";
            if (!this.trailingZeros) {
                fraction = fraction.replace(/0+$/, "");
            }
            if (whole == "0" && !this.leadingZero && fraction != "") {
                whole = "";
            }
            if (this.useGrouping) {
                whole = group(whole);
            }
            var result:String = whole + (fraction == "" ? "" : this.decimalSeparator + fraction);
            if (this.digitsType != NationalDigitsType.EUROPEAN) {
                var first:uint = this.digitsType;
                result = result.replace(/[0-9]/g, function(digit:String, ...rest):String {
                    return String.fromCharCode(first + int(digit));
                });
            }
            return result;
        }

        // Without an exponent, and halves to the even digit.
        private static function plain(value:Number, digits:int):String {
            var text:String = String(value);
            var e:int = text.indexOf("e");
            var exponent:int = 0;
            if (e >= 0) {
                exponent = int(text.substr(e + 1).replace("+", ""));
                text = text.substr(0, e);
            }
            var point:int = text.indexOf(".");
            var all:String = text.replace(".", "");
            point = (point < 0 ? all.length : point) + exponent;
            while (point < 1) {
                all = "0" + all;
                point++;
            }
            while (all.length < point + digits) {
                all += "0";
            }
            var rest:String = all.substr(point + digits);
            all = all.substr(0, point + digits);
            var last:int = int(all.charAt(all.length - 1));
            var up:Boolean = rest.charAt(0) > "5" ||
                (rest.charAt(0) == "5" && (/[1-9]/.test(rest.substr(1)) || last % 2 == 1));
            if (up) {
                var i:int = all.length - 1;
                while (i >= 0 && all.charAt(i) == "9") {
                    i--;
                }
                var zeros:String = all.substr(i + 1).replace(/9/g, "0");
                if (i < 0) {
                    all = "1" + zeros;
                    point++;
                } else {
                    all = all.substr(0, i) + (int(all.charAt(i)) + 1) + zeros;
                }
            }
            return all.substr(0, point) + (digits > 0 ? "." + all.substr(point) : "");
        }

        private function group(whole:String):String {
            var sizes:Array = this.groupingPattern.split(";");
            var result:String = "";
            var size:int = 0;
            for (var i:int = 0; whole != ""; i++) {
                if (i >= sizes.length) {
                    return whole + result;
                }
                if (sizes[i] != "*") {
                    size = int(sizes[i]);
                } else {
                    i--;
                }
                if (whole.length <= size) {
                    break;
                }
                result = this.groupingSeparator + whole.substr(-size) + result;
                whole = whole.substr(0, whole.length - size);
            }
            return whole + result;
        }

        // The number in a text such as `1,234.5`; NaN if it isn't one.
        internal function read(text:String):Number {
            var european:String = "";
            for (var i:int = 0; i < text.length; i++) {
                var digit:int = text.charCodeAt(i) - this.digitsType;
                european += digit >= 0 && digit <= 9 ? String(digit) : text.charAt(i);
            }
            if (this.groupingSeparator != "") {
                european = european.split(this.groupingSeparator).join("");
            }
            var parts:Array = european.split(this.decimalSeparator);
            if (parts.length > 2 || !/^\d*$/.test(parts[0]) || (parts.length == 2 && !/^\d*$/.test(parts[1]))) {
                return NaN;
            }
            var joined:String = parts.join(".");
            return /\d/.test(joined) ? Number(joined) : NaN;
        }

        internal function isPart(character:String):Boolean {
            var digit:int = character.charCodeAt(0) - this.digitsType;
            return (character >= "0" && character <= "9") || (digit >= 0 && digit <= 9) ||
                character == this.decimalSeparator || character == this.groupingSeparator;
        }
    }
}
