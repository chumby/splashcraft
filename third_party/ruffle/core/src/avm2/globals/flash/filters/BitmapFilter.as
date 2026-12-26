package flash.filters {
    [Ruffle(InstanceAllocator)]
    public class BitmapFilter {
        public function clone():BitmapFilter {
            return null;
        }

        // SplashCraft: how the real player keeps the filters' values.

        internal static function within(value:Number, least:Number, most:Number):Number {
            return value < least ? least : value > most ? most : value;
        }

        // Kept in a byte.
        internal static function unit(value:Number):Number {
            return int(within(value, 0, 1) * 255) / 255;
        }

        internal static function blur(value:Number):Number {
            return within(value, 0, 255);
        }

        internal static function force(value:Number):Number {
            return int(within(value, 0, 255) * 256) / 256;
        }

        internal static function passes(value:Number):int {
            return int(within(value, 0, 15));
        }

        internal static function shift(value:Number):Number {
            return within(value, -65535, 65535);
        }

        internal static function side(value:String):String {
            check(value, "type");
            return value == "inner" || value == "outer" ? value : "full";
        }

        internal static function check(value:Object, what:String):void {
            if (value == null) {
                throw new TypeError("Error #2007: Parameter " + what + " must be non-null.", 2007);
            }
        }
    }
}
