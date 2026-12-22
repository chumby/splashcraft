// Intrinsic declarations for as2c (original work, MIT OR Apache-2.0).

intrinsic class MovieClipLoader
{
	function MovieClipLoader();

	function addListener(listener:Object):Boolean;
	function getProgress(target:Object):Object;
	function loadClip(url:String, target:Object):Boolean;
	function removeListener(listener:Object):Boolean;
	function unloadClip(target:Object):Boolean;

	function onLoadComplete(target:MovieClip, httpStatus:Number):Void;
	function onLoadError(target:MovieClip, errorCode:String, httpStatus:Number):Void;
	function onLoadInit(target:MovieClip):Void;
	function onLoadProgress(target:MovieClip, loadedBytes:Number, totalBytes:Number):Void;
	function onLoadStart(target:MovieClip):Void;

	// SWF Player 8 and 9 additions.
	var checkPolicyFile:Boolean;
}
