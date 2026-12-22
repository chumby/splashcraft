// SplashCraft's runtime Strings support (see ../../README.md). Original code.
package fl.lang {
	import flash.events.Event;
	import flash.events.EventDispatcher;
	import flash.events.IOErrorEvent;
	import flash.events.SecurityErrorEvent;
	import flash.net.URLLoader;
	import flash.net.URLRequest;
	import flash.system.Capabilities;

	/**
	 * Strings for the current language, loaded from the Strings panel's XLIFF files, and the
	 * text fields waiting for them.
	 */
	public class Locale extends EventDispatcher {
		private static var defaultLang:String = "";
		/** Language code → its files' paths, in the order added. */
		private static var paths:Object = {};
		private static var codes:Array = [];
		/** Language code → (string ID → string). */
		private static var strings:Object = {};
		private static var ids:Array = [];
		private static var waiting:Array = [];
		private static var current:String = null;
		private static var loaded:Boolean = false;
		private static var loading:String = null;
		private static var replace:Boolean = true;
		private static var onLoad:Function = null;

		/** Whether loaded strings go into the waiting text fields by themselves. */
		public static function get autoReplace():Boolean {
			return replace;
		}

		public static function set autoReplace(v:Boolean):void {
			replace = v;
		}

		/** The language codes that have files, in the order added. */
		public static function get languageCodeArray():Array {
			return codes.concat();
		}

		/** The string IDs of the language loaded. */
		public static function get stringIDArray():Array {
			return ids.concat();
		}

		public static function setDefaultLang(langCode:String):void {
			defaultLang = langCode;
		}

		public static function getDefaultLang():String {
			return defaultLang;
		}

		public static function addXMLPath(langCode:String, path:String):void {
			if (paths[langCode] == undefined) {
				paths[langCode] = [];
				codes.push(langCode);
			}
			(paths[langCode] as Array).push(path);
		}

		/** Fills `instance.text` with string `stringID` once the language is loaded. `instance`
		 * is a text field, or `{parent: container, instanceName: name}` for one not there yet. */
		public static function addDelayedInstance(instance:Object, stringID:String):void {
			waiting.push({instance: instance, id: stringID});
			if (loaded && replace) {
				fill();
			}
		}

		/** Whether a language's strings are loaded. */
		public static function checkXMLStatus():Boolean {
			return loaded;
		}

		/** A function called with `true` or `false` when a language file has loaded (or not). */
		public static function setLoadCallback(f:Function):void {
			onLoad = f;
		}

		public static function loadString(id:String):String {
			return loadStringEx(id, current);
		}

		public static function loadStringEx(stringID:String, languageCode:String):String {
			var t:Object = strings[languageCode];
			if (t == null || t[stringID] == undefined) {
				return null;
			}
			return String(t[stringID]);
		}

		public static function setString(stringID:String, languageCode:String, stringValue:String):void {
			if (strings[languageCode] == undefined) {
				strings[languageCode] = {};
			}
			strings[languageCode][stringID] = stringValue;
		}

		/** Takes the player's language, or the default one. */
		public static function initialize():void {
			if (current == null) {
				current = pick("");
			}
		}

		/** Loads language `xmlLanguageCode`'s strings ("" for the player's or the default). */
		public static function loadLanguageXML(xmlLanguageCode:String, customXmlCompleteCallback:Function = null):void {
			var code:String = pick(xmlLanguageCode);
			if (customXmlCompleteCallback != null) {
				onLoad = customXmlCompleteCallback;
			}
			if (code == loading) {
				return;
			}
			if (strings[code] != undefined && code == current && loaded) {
				done(true);
				return;
			}
			current = code;
			loaded = false;
			loading = code;
			var list:Array = paths[code] as Array;
			if (list == null || list.length == 0) {
				loading = null;
				done(false);
				return;
			}
			load(code, list, 0);
		}

		private static function pick(code:String):String {
			if (code != null && code != "") {
				return code;
			}
			var player:String = Capabilities.language;
			if (paths[player] != undefined) {
				return player;
			}
			if (defaultLang != "") {
				return defaultLang;
			}
			return codes.length > 0 ? codes[0] : "";
		}

		private static function load(code:String, list:Array, i:int):void {
			if (i >= list.length) {
				if (loading == code) {
					loading = null;
				}
				done(false);
				return;
			}
			var loader:URLLoader = new URLLoader();
			var failed:Function = function (e:Event):void {
				load(code, list, i + 1);
			};
			loader.addEventListener(Event.COMPLETE, function (e:Event):void {
				if (loading != code) {
					return;
				}
				try {
					parse(code, String(loader.data));
				} catch (err:Error) {
					load(code, list, i + 1);
					return;
				}
				loading = null;
				loaded = true;
				if (replace) {
					fill();
				}
				done(true);
			});
			loader.addEventListener(IOErrorEvent.IO_ERROR, failed);
			loader.addEventListener(SecurityErrorEvent.SECURITY_ERROR, failed);
			try {
				loader.load(new URLRequest(String(list[i])));
			} catch (err:Error) {
				load(code, list, i + 1);
			}
		}

		private static function parse(code:String, text:String):void {
			var x:XML = new XML(text);
			var table:Object = {};
			var found:Array = [];
			for each (var unit:XML in x.descendants("trans-unit")) {
				var id:String = String(unit.@resname);
				if (id == "") {
					continue;
				}
				var source:XMLList = unit.elements("source");
				table[id] = source.length() > 0 ? source[0].toString() : "";
				found.push(id);
			}
			strings[code] = table;
			ids = found;
		}

		private static function fill():void {
			var still:Array = [];
			for each (var w:Object in waiting) {
				var target:Object = w.instance;
				if (target != null && target.hasOwnProperty("instanceName") && target.hasOwnProperty("parent")) {
					target = target.parent == null ? null : target.parent[target.instanceName];
				}
				var s:String = loadString(w.id);
				if (target == null || s == null) {
					still.push(w);
					continue;
				}
				target.text = s;
			}
			waiting = still;
		}

		private static function done(ok:Boolean):void {
			if (onLoad != null) {
				onLoad(ok);
			}
		}
	}
}
