// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class flash.net.FileReference
{
	var creationDate:Date;
	var creator:String;
	var modificationDate:Date;
	var name:String;
	var size:Number;
	var type:String;

	function FileReference();

	function addListener(listener:Object):Void;
	function browse(typeList:Array):Boolean;
	function cancel():Void;
	function download(url:String, defaultFileName:String):Boolean;
	function removeListener(listener:Object):Boolean;
	function upload(url:String, uploadDataFieldName:String, testUpload:Boolean):Boolean;

	// SWF Player 9 additions.
	var postData:String;
}
