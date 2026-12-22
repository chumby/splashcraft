// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.net.FileReferenceList
{
	var fileList:Array;

	function FileReferenceList();

	function addListener(listener:Object):Void;
	function browse(typeList:Array):Boolean;
	function removeListener(listener:Object):Boolean;
}
