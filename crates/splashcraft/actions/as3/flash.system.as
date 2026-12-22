// flash.system.as — the player, security, application domains and input methods.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.system {
// Information about and control of the player process.
class System {
	// The memory used by the player, in bytes.
	static var totalMemory:uint;
	static var freeMemory:Number;
	static var ime:IME;
	static var privateMemory:Number;
	static var totalMemoryNumber:Number;
	// Whether text files are read as code-page text instead of Unicode.
	static var useCodePage:Boolean;
	static var vmVersion:String;
	static function disposeXML(node:XML):void;
	static function exit(code:uint):void;
	static function gc():void;
	static function pause():void;
	static function resume():void;
	// Copies text to the system clipboard.
	static function setClipboard(string:String):void;
}
// Read-only information about the player and the computer it runs on.
class Capabilities {
	static var avHardwareDisable:Boolean;
	static var cpuArchitecture:String;
	static var hasAccessibility:Boolean;
	static var hasAudio:Boolean;
	static var hasAudioEncoder:Boolean;
	static var hasEmbeddedVideo:Boolean;
	static var hasIME:Boolean;
	static var hasMP3:Boolean;
	static var hasPrinting:Boolean;
	static var hasScreenBroadcast:Boolean;
	static var hasScreenPlayback:Boolean;
	static var hasStreamingAudio:Boolean;
	static var hasStreamingVideo:Boolean;
	static var hasTLS:Boolean;
	static var hasVideoEncoder:Boolean;
	// Whether this is a debugger version of the player.
	static var isDebugger:Boolean;
	static var isEmbeddedInAcrobat:Boolean;
	// The language code of the system, such as "en".
	static var language:String;
	static var localFileReadDisable:Boolean;
	static var manufacturer:String;
	static var maxLevelIDC:String;
	// The operating system name.
	static var os:String;
	static var pixelAspectRatio:Number;
	// The kind of player: "PlugIn", "ActiveX", "StandAlone", "External" or "Desktop".
	static var playerType:String;
	static var screenColor:String;
	static var screenDPI:Number;
	static var screenResolutionX:Number;
	static var screenResolutionY:Number;
	static var serverString:String;
	static var supports32BitProcesses:Boolean;
	static var supports64BitProcesses:Boolean;
	static var touchscreenType:String;
	// The player platform and version, such as "WIN 10,2,152,26".
	static var version:String;
}
// Security sandbox settings and cross-domain permissions.
class Security {
	static const LOCAL_TRUSTED:String;
	static const LOCAL_WITH_FILE:String;
	static const LOCAL_WITH_NETWORK:String;
	static const REMOTE:String;
	static var exactSettings:Boolean;
	// The sandbox this SWF runs in.
	static var sandboxType:String;
	// Lets SWFs from the given domains script this SWF.
	static function allowDomain(...domains):void;
	static function allowInsecureDomain(...domains):void;
	// Loads a cross-domain policy file from a URL.
	static function loadPolicyFile(url:String):void;
	static function showSettings(panel:String = "default"):void;
}
// Pages of the SWF Player Settings dialog, for Security.showSettings.
class SecurityPanel {
	static const CAMERA:String;
	static const DEFAULT:String;
	static const DISPLAY:String;
	static const LOCAL_STORAGE:String;
	static const MICROPHONE:String;
	static const PRIVACY:String;
	static const SETTINGS_MANAGER:String;
}
// The security domain to load a SWF into.
class SecurityDomain {
	// The security domain of the current SWF.
	static var currentDomain:SecurityDomain;
}
// A partition of class definitions, shared or separated between loaded SWFs.
class ApplicationDomain {
	// The application domain of the running code.
	static var currentDomain:ApplicationDomain;
	var domainMemory:ByteArray;
	static var MIN_DOMAIN_MEMORY_LENGTH:uint;
	var parentDomain:ApplicationDomain;
	function ApplicationDomain(parentDomain:ApplicationDomain = null);
	// Returns a class or other definition by its qualified name.
	function getDefinition(name:String):Object;
	function hasDefinition(name:String):Boolean;
}
// Settings for loading a SWF or image with a Loader.
class LoaderContext {
	var allowCodeImport:Boolean;
	var allowLoadBytesCodeExecution:Boolean;
	// The application domain to put the loaded classes in.
	var applicationDomain:ApplicationDomain;
	// Whether to check for a policy file before loading.
	var checkPolicyFile:Boolean;
	var securityDomain:SecurityDomain;
	function LoaderContext(checkPolicyFile:Boolean = false, applicationDomain:ApplicationDomain = null, securityDomain:SecurityDomain = null);
}
// Control of the operating system's input method editor.
class IME extends EventDispatcher {
	static var constructOK:Boolean;
	static var conversionMode:String;
	// Whether the IME is on.
	static var enabled:Boolean;
	static var isSupported:Boolean;
	static function compositionAbandoned():void;
	static function compositionSelectionChanged(start:int, end:int):void;
	static function doConversion():void;
	static function setCompositionString(composition:String):void;
	event imeComposition:IMEEvent;
}
// Conversion modes for IME.conversionMode.
class IMEConversionMode {
	static const ALPHANUMERIC_FULL:String;
	static const ALPHANUMERIC_HALF:String;
	static const CHINESE:String;
	static const JAPANESE_HIRAGANA:String;
	static const JAPANESE_KATAKANA_FULL:String;
	static const JAPANESE_KATAKANA_HALF:String;
	static const KOREAN:String;
	static const UNKNOWN:String;
}
// Values for Capabilities.touchscreenType.
class TouchscreenType {
	static const FINGER:String;
	static const NONE:String;
	static const STYLUS:String;
}
// Sends a command to the player host (standalone player or browser).
function fscommand(command:String, args:String = ""):void;
}
