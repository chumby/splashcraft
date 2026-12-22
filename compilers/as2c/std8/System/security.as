// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class System.security
{
	static function allowDomain(domain:String):Void;
	static function allowInsecureDomain(domain:String):Void;
	static function loadPolicyFile(url:String):Void;

	// SWF Player 8 additions.
	static var sandboxType:String;

	static function escapeDomain(domain:String):String;
}
