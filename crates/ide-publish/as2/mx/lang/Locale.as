// SplashCraft's runtime Strings support for ActionScript 2.0 (original code): the class a
// published movie uses when its Strings panel replaces strings at runtime. The movie's
// `__Locale.stringsActions` set-up names the FLA, the default language and each language's
// XLIFF files, then calls initialize() (automatic) or sets autoReplace to false (the movie's
// own code loads the language). Each text field with a string ID gets its string straight
// away once the language is loaded, or through addDelayedInstance when it is.
class mx.lang.Locale {
	private static var flaName:String = "";
	private static var defaultLang:String = "";
	/** Language code → Array of its files' paths, in the order added. */
	private static var paths:Object = new Object();
	private static var codes:Array = new Array();
	/** Language code → (string ID → string). */
	private static var strings:Object = new Object();
	private static var ids:Array = new Array();
	private static var waiting:Array = new Array();
	private static var current:String = null;
	private static var loaded:Boolean = false;
	private static var loading:String = null;
	private static var replace:Boolean = true;
	private static var onLoad:Function = null;

	/** Whether loaded strings go into the waiting text fields by themselves. */
	public static function get autoReplace():Boolean {
		return replace;
	}

	public static function set autoReplace(v:Boolean):Void {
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

	public static function setFlaName(name:String):Void {
		flaName = name;
	}

	public static function getFlaName():String {
		return flaName;
	}

	public static function setDefaultLang(langCode:String):Void {
		defaultLang = langCode;
	}

	public static function getDefaultLang():String {
		return defaultLang;
	}

	public static function addXMLPath(langCode:String, path:String):Void {
		if (paths[langCode] == undefined) {
			paths[langCode] = new Array();
			codes.push(langCode);
		}
		paths[langCode].push(path);
	}

	/** Fills `instance.text` with string `stringID` once the language is loaded. */
	public static function addDelayedInstance(instance:Object, stringID:String):Void {
		waiting.push({instance: instance, id: stringID});
		if (loaded && replace) {
			fill();
		}
	}

	/** Whether a language's strings are loaded. */
	public static function checkXMLStatus():Boolean {
		return loaded;
	}

	/** A function called with true or false when a language file has loaded (or not). */
	public static function setLoadCallback(f:Function):Void {
		onLoad = f;
	}

	public static function loadString(id:String):String {
		return loadStringEx(id, current);
	}

	public static function loadStringEx(stringID:String, languageCode:String):String {
		var t:Object = strings[languageCode];
		if (t == undefined || t[stringID] == undefined) {
			return null;
		}
		return String(t[stringID]);
	}

	public static function setString(stringID:String, languageCode:String, stringValue:String):Void {
		if (strings[languageCode] == undefined) {
			strings[languageCode] = new Object();
		}
		strings[languageCode][stringID] = stringValue;
	}

	/** Loads the player's language, or the default one, when strings replace themselves. */
	public static function initialize():Void {
		current = pick("");
		if (replace) {
			loadLanguageXML("");
		}
	}

	/** Loads language `xmlLanguageCode`'s strings ("" for the player's or the default). */
	public static function loadLanguageXML(xmlLanguageCode:String, customXmlCompleteCallback:Function):Void {
		var code:String = pick(xmlLanguageCode);
		if (customXmlCompleteCallback != undefined) {
			onLoad = customXmlCompleteCallback;
		}
		if (code == loading) {
			return;
		}
		current = code;
		loaded = false;
		loading = code;
		var list:Array = paths[code];
		if (list == undefined || list.length == 0) {
			loading = null;
			done(false);
			return;
		}
		load(code, list, 0);
	}

	private static function pick(code:String):String {
		if (code != undefined && code != "") {
			return code;
		}
		var player:String = System.capabilities.language;
		if (paths[player] != undefined) {
			return player;
		}
		if (defaultLang != "") {
			return defaultLang;
		}
		return codes.length > 0 ? codes[0] : "";
	}

	private static function load(code:String, list:Array, i:Number):Void {
		if (i >= list.length) {
			if (loading == code) {
				loading = null;
			}
			done(false);
			return;
		}
		var x:XML = new XML();
		x.ignoreWhite = true;
		x.onLoad = function(ok:Boolean):Void {
			if (mx.lang.Locale.loading != code) {
				return;
			}
			if (!ok || this.status != 0) {
				mx.lang.Locale.load(code, list, i + 1);
				return;
			}
			mx.lang.Locale.parse(code, this);
			mx.lang.Locale.loading = null;
			mx.lang.Locale.loaded = true;
			if (mx.lang.Locale.replace) {
				mx.lang.Locale.fill();
			}
			mx.lang.Locale.done(true);
		};
		x.load(list[i]);
	}

	private static function parse(code:String, x:XML):Void {
		var table:Object = new Object();
		var found:Array = new Array();
		var stack:Array = [x.firstChild];
		while (stack.length > 0) {
			var n:XMLNode = XMLNode(stack.pop());
			for (; n != null; n = n.nextSibling) {
				if (n.nodeType != 1) {
					continue;
				}
				if (n.nodeName == "trans-unit" && n.attributes.resname != undefined) {
					var text:String = "";
					for (var c:XMLNode = n.firstChild; c != null; c = c.nextSibling) {
						if (c.nodeName == "source") {
							for (var t:XMLNode = c.firstChild; t != null; t = t.nextSibling) {
								text += t.nodeValue;
							}
						}
					}
					table[n.attributes.resname] = text;
					found.push(n.attributes.resname);
				} else if (n.firstChild != null) {
					stack.push(n.firstChild);
				}
			}
		}
		strings[code] = table;
		ids = found;
	}

	private static function fill():Void {
		var still:Array = new Array();
		for (var k:Number = 0; k < waiting.length; k++) {
			var w:Object = waiting[k];
			var s:String = loadString(w.id);
			if (w.instance == undefined || s == null) {
				still.push(w);
				continue;
			}
			w.instance.text = s;
		}
		waiting = still;
	}

	private static function done(ok:Boolean):Void {
		if (onLoad != null) {
			onLoad(ok);
		}
	}
}
