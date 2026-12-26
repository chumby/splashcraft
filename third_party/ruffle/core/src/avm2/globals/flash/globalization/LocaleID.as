package flash.globalization {
    [API("667")]
    public final class LocaleID {
        // SplashCraft: takes the name apart.
        public static const DEFAULT:String = "i-default";

        private var _name:String;
        private var _parts:Array;
        private var _keys:Object = {};

        public function LocaleID(name:String) {
            if (name == null) {
                Error.throwError(TypeError, 2007, "name");
            }
            this._name = LocaleData.tidy(name);
            this._parts = this._name.split("-");
            var at:int = name.indexOf("@");
            if (at >= 0) {
                this._name += name.substr(at);
                for each (var pair:String in name.substr(at + 1).split(";")) {
                    var equals:int = pair.indexOf("=");
                    if (equals > 0) {
                        this._keys[pair.substr(0, equals)] = pair.substr(equals + 1);
                    }
                }
            }
        }

        public function get lastOperationStatus():String {
            return LastOperationStatus.NO_ERROR;
        }

        public function get name():String {
            return this._name;
        }

        public function getKeysAndValues():Object {
            return this._keys;
        }

        public function getLanguage():String {
            return this._parts[0];
        }

        public function getScript():String {
            return part(/^[A-Z][a-z]{3}$/);
        }

        public function getRegion():String {
            return part(/^([A-Z]{2}|\d{3})$/);
        }

        public function getVariant():String {
            return part(/^([A-Z0-9]{5,8}|\d[A-Z0-9]{3})$/);
        }

        private function part(kind:RegExp):String {
            for (var i:int = 1; i < this._parts.length; i++) {
                if (kind.test(this._parts[i])) {
                    return this._parts[i];
                }
            }
            return "";
        }

        public function isRightToLeft():Boolean {
            var script:String = getScript();
            return script == "" ? /^(ar|dv|fa|he|iw|ks|ps|ur|yi|ug|sd)$/.test(getLanguage()) :
                /^(Arab|Hebr|Thaa|Syrc|Nkoo)$/.test(script);
        }

        // Those of `have` in a wanted language, the exact ones and the language alone first.
        public static function determinePreferredLocales(
            want:Vector.<String>,
            have:Vector.<String>,
            keyword:String = "userinterface"
        ):Vector.<String> {
            if (want == null) {
                Error.throwError(TypeError, 2007, "want");
            }
            if (have == null) {
                Error.throwError(TypeError, 2007, "have");
            }
            var result:Vector.<String> = new Vector.<String>();
            for each (var wanted:String in want) {
                var name:String = LocaleData.tidy(wanted);
                var language:String = name.split("-")[0];
                for (var round:int = 0; round < 3; round++) {
                    for each (var one:String in have) {
                        var tidied:String = LocaleData.tidy(one);
                        var fits:Boolean = round == 0 ? tidied == name :
                            (round == 1 ? tidied == language : tidied.split("-")[0] == language);
                        if (fits && result.indexOf(one) < 0) {
                            result.push(one);
                        }
                    }
                }
            }
            return result;
        }
    }
}
