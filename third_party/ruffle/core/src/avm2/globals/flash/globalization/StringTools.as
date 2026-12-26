package flash.globalization {
    [API("667")]
    public final class StringTools {
        // SplashCraft: with the two rules that depend on the language.
        private var _locale:LocaleData;
        private var _requested:String;
        private var _status:String;
        private var _turkish:Boolean;

        public function StringTools(requestedLocaleIDName:String) {
            this._locale = new LocaleData(requestedLocaleIDName);
            this._requested = LocaleData.tidy(requestedLocaleIDName);
            this._status = this._locale.status;
            this._turkish = /^(tr|az)\b/.test(LocaleData.tidy(requestedLocaleIDName));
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

        public function toLowerCase(s:String):String {
            if (s == null) {
                Error.throwError(TypeError, 2007, "s");
            }
            this._status = LastOperationStatus.NO_ERROR;
            if (this._turkish) {
                s = s.replace(/I/g, "\u0131").replace(/\u0130/g, "i");
            }
            return s.toLowerCase();
        }

        public function toUpperCase(s:String):String {
            if (s == null) {
                Error.throwError(TypeError, 2007, "s");
            }
            this._status = LastOperationStatus.NO_ERROR;
            if (this._turkish) {
                s = s.replace(/i/g, "\u0130");
            }
            return s.replace(/\u00DF/g, "SS").toUpperCase();
        }
    }
}
