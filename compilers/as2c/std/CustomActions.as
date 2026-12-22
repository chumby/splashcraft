// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class CustomActions
{
	static function get(name:String):String;
	static function install(name:String, data:String):Boolean;
	static function list():Array;
	static function uninstall(name:String):Boolean;
}
