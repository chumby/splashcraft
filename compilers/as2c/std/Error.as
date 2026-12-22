// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class Error
{
	var message:String;
	var name:String;

	function Error(message:String);

	function toString():String;
}
