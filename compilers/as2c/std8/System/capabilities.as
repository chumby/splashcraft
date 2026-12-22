// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class System.capabilities
{
	static var avHardwareDisable:Boolean;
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
	static var hasVideoEncoder:Boolean;
	static var isDebugger:Boolean;
	static var language:String;
	static var localFileReadDisable:Boolean;
	static var manufacturer:String;
	static var os:String;
	static var pixelAspectRatio:Number;
	static var playerType:String;
	static var screenColor:String;
	static var screenDPI:Number;
	static var screenResolutionX:Number;
	static var screenResolutionY:Number;
	static var serverString:String;
	static var version:String;

	// No new members in SWF Player 8; kept so SWF 8 lookups resolve here.

	static var MIMETypes:String;
	static var audioMIMETypes:Array;
	static var has4WayKeyAS:Boolean;
	static var hasCMIDI:Boolean;
	static var hasCompoundSound:Boolean;
	static var hasDataLoading:Boolean;
	static var hasEmail:Boolean;
	static var hasMFI:Boolean;
	static var hasMIDI:Boolean;
	static var hasMMS:Boolean;
	static var hasMappableSoftKeys:Boolean;
	static var hasMouse:Boolean;
	static var hasQWERTYKeyboard:Boolean;
	static var hasSMAF:Boolean;
	static var hasSMS:Boolean;
	static var hasSharedObjects:Boolean;
	static var hasStylus:Boolean;
	static var hasXMLSocket:Boolean;
	static var imageMIMETypes:Array;
	static var input:String;
	static var screenOrientation:String;
	static var softKeyCount:Number;
	static var videoMIMETypes:Array;
	static var windowlessDisable:Boolean;
}
