package flash.globalization {
    [API("667")]
    public final class DateTimeFormatter {
        // SplashCraft: formats; the locales are in LocaleData.
        private var _locale:LocaleData;
        private var _requested:String;
        private var _status:String;
        private var _dateStyle:String;
        private var _timeStyle:String;
        private var _pattern:String;

        public function DateTimeFormatter(
            requestedLocaleIDName:String,
            dateStyle:String = "long",
            timeStyle:String = "long"
        ) {
            this._locale = new LocaleData(requestedLocaleIDName);
            this._requested = LocaleData.tidy(requestedLocaleIDName);
            this.setDateTimeStyles(dateStyle, timeStyle);
            this._status = this._locale.status;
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
            return this._status;
        }

        public function getDateStyle():String {
            return this._dateStyle;
        }

        public function getTimeStyle():String {
            return this._timeStyle;
        }

        public function getDateTimePattern():String {
            return this._pattern;
        }

        public function getFirstWeekday():int {
            this._status = LastOperationStatus.NO_ERROR;
            return this._locale.firstWeekday;
        }

        public function getMonthNames(nameStyle:String = "full", context:String = "standalone"):Vector.<String> {
            return names(nameStyle, context, this._locale.months, this._locale.shortMonths, this._locale.shortMonths);
        }

        public function getWeekdayNames(nameStyle:String = "full", context:String = "standalone"):Vector.<String> {
            return names(
                nameStyle, context, this._locale.weekdays, this._locale.shortWeekdays, this._locale.narrowWeekdays
            );
        }

        private function names(style:String, context:String, full:Array, long:Array, short:Array):Vector.<String> {
            check(style, "nameStyle", [
                DateTimeNameStyle.FULL, DateTimeNameStyle.LONG_ABBREVIATION, DateTimeNameStyle.SHORT_ABBREVIATION
            ]);
            check(context, "context", [DateTimeNameContext.STANDALONE, DateTimeNameContext.FORMAT]);
            this._status = LastOperationStatus.NO_ERROR;
            var from:Array = style == DateTimeNameStyle.FULL ? full :
                (style == DateTimeNameStyle.LONG_ABBREVIATION ? long : short);
            return Vector.<String>(from);
        }

        private static function check(value:String, name:String, allowed:Array):void {
            if (value == null) {
                Error.throwError(TypeError, 2007, name);
            }
            if (allowed.indexOf(value) < 0) {
                Error.throwError(ArgumentError, 2008, name);
            }
        }

        public function setDateTimeStyles(dateStyle:String, timeStyle:String):void {
            var allowed:Array = [DateTimeStyle.LONG, DateTimeStyle.MEDIUM, DateTimeStyle.SHORT, DateTimeStyle.NONE];
            check(dateStyle, "dateStyle", allowed);
            check(timeStyle, "timeStyle", allowed);
            this._dateStyle = dateStyle;
            this._timeStyle = timeStyle;
            var date:String = this._locale.dates[dateStyle];
            var time:String = this._locale.times[timeStyle];
            this._pattern = date + (date != "" && time != "" ? " " : "") + time;
            this._status = LastOperationStatus.NO_ERROR;
        }

        public function setDateTimePattern(pattern:String):void {
            if (pattern == null) {
                Error.throwError(TypeError, 2007, "pattern");
            }
            var letters:String = pattern.replace(/'[^']*('|$)/g, "");
            if (/[A-Za-z]/.test(letters.replace(/[GyMdhHkKmsSEDFwWaQzZv]/g, ""))) {
                this._status = LastOperationStatus.PATTERN_SYNTAX_ERROR;
                return;
            }
            this._pattern = pattern;
            this._dateStyle = DateTimeStyle.CUSTOM;
            this._timeStyle = DateTimeStyle.CUSTOM;
            this._status = LastOperationStatus.NO_ERROR;
        }

        public function format(dateTime:Date):String {
            if (dateTime == null) {
                Error.throwError(TypeError, 2007, "dateTime");
            }
            return write(dateTime, -dateTime.timezoneOffset);
        }

        public function formatUTC(dateTime:Date):String {
            if (dateTime == null) {
                Error.throwError(TypeError, 2007, "dateTime");
            }
            return write(dateTime, 0);
        }

        // `zone` is in minutes. The fields are read as if the moved time were a UTC time.
        private function write(dateTime:Date, zone:int):String {
            this._status = LastOperationStatus.NO_ERROR;
            var date:Date = new Date(dateTime.time + zone * 60000);
            var result:String = "";
            var pattern:String = this._pattern;
            var at:int = 0;
            while (at < pattern.length) {
                var c:String = pattern.charAt(at);
                if (c == "'") {
                    if (pattern.charAt(at + 1) == "'") {
                        result += "'";
                        at += 2;
                        continue;
                    }
                    for (at++; at < pattern.length; at++) {
                        if (pattern.charAt(at) == "'") {
                            if (pattern.charAt(at + 1) != "'") {
                                break;
                            }
                            at++;
                        }
                        result += pattern.charAt(at);
                    }
                    at++;
                } else if (/[A-Za-z]/.test(c)) {
                    var count:int = 1;
                    while (pattern.charAt(at + count) == c) {
                        count++;
                    }
                    result += field(c, count, date, zone);
                    at += count;
                } else {
                    result += c;
                    at++;
                }
            }
            return result;
        }

        private static function pad(value:int, count:int):String {
            var text:String = String(value);
            while (text.length < count) {
                text = "0" + text;
            }
            return text;
        }

        private function field(c:String, count:int, date:Date, zone:int):String {
            var hours:int = date.hoursUTC;
            var first:Number = Date.UTC(date.fullYearUTC, 0, 1);
            var day:int = Math.floor((date.time - first) / 86400000);
            switch (c) {
                case "G": return date.fullYearUTC > 0 ? "AD" : "BC";
                case "y": return count == 2 || count == 3 ?
                    pad(date.fullYearUTC % 100, 2) : pad(date.fullYearUTC, count);
                case "M":
                    if (count > 4) {
                        return this._locale.months[date.monthUTC].charAt(0);
                    }
                    return count == 4 ? this._locale.months[date.monthUTC] :
                        (count == 3 ? this._locale.shortMonths[date.monthUTC] : pad(date.monthUTC + 1, count));
                case "d": return pad(date.dateUTC, count);
                case "D": return pad(day + 1, count);
                case "F": return pad(Math.floor((date.dateUTC - 1) / 7) + 1, count);
                case "E":
                    return (count > 4 ? this._locale.narrowWeekdays :
                        (count == 4 ? this._locale.weekdays : this._locale.shortWeekdays))[date.dayUTC];
                case "a": return hours < 12 ? "AM" : "PM";
                case "H": return pad(hours, count);
                case "k": return pad(hours == 0 ? 24 : hours, count);
                case "K": return pad(hours % 12, count);
                case "h": return pad(hours % 12 == 0 ? 12 : hours % 12, count);
                case "m": return pad(date.minutesUTC, count);
                case "s": return pad(date.secondsUTC, count);
                case "S": return pad(Math.floor(date.millisecondsUTC / Math.pow(10, 3 - Math.min(count, 3))), Math.min(count, 3));
                case "Q":
                    var quarter:int = Math.floor(date.monthUTC / 3) + 1;
                    return count > 3 ? ["1st", "2nd", "3rd", "4th"][quarter - 1] + " quarter" :
                        (count == 3 ? "Q" + quarter : pad(quarter, count));
                case "w": return pad(week(date, day), count);
                case "W":
                    var from:int = (new Date(Date.UTC(date.fullYearUTC, date.monthUTC, 1)).dayUTC - this._locale.firstWeekday + 7) % 7;
                    var number:int = Math.floor((date.dateUTC - 1 + from) / 7);
                    return pad(this._locale.firstWeekday == 0 || from <= 3 ? number + 1 : number, count);
            }
            // The zone: z, Z, v.
            var minutes:int = Math.abs(zone);
            var sign:String = zone < 0 ? "-" : "+";
            var offset:String = pad(Math.floor(minutes / 60), 2) + (c == "Z" ? "" : ":") + pad(minutes % 60, 2);
            return (c == "Z" ? "" : "GMT") + sign + offset;
        }

        // Of the year: from the one with 1 January, or from the first with four days where weeks
        // begin on Monday.
        private function week(date:Date, day:int):int {
            var firstDay:int = this._locale.firstWeekday;
            var least:int = firstDay == 0 ? 1 : 4;
            var column:int = (date.dayUTC - firstDay + 7) % 7;
            // The day of the year on which this week begins.
            var start:int = day - column;
            var length:int = (Date.UTC(date.fullYearUTC + 1, 0, 1) - Date.UTC(date.fullYearUTC, 0, 1)) / 86400000;
            if (start + 7 - length >= least) {
                return 1;
            }
            if (start < 0 && start + 7 < least) {
                // It belongs to the year before.
                var last:Date = new Date(Date.UTC(date.fullYearUTC - 1, 11, 31));
                return week(last, (last.time - Date.UTC(last.fullYearUTC, 0, 1)) / 86400000);
            }
            var one:int = ((start % 7) + 7) % 7;
            return Math.floor((start - one) / 7) + (one >= least ? 2 : 1);
        }
    }
}
