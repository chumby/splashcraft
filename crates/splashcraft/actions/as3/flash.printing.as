// flash.printing.as — printing pages of the movie.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.printing {
// A print job: show the print dialog, add pages, then send them to the printer.
class PrintJob extends EventDispatcher {
	static var isSupported:Boolean;
	var orientation:String;
	var pageHeight:int;
	var pageWidth:int;
	var paperHeight:int;
	var paperWidth:int;
	function PrintJob();
	// Adds a sprite as a page of the job.
	function addPage(sprite:Sprite, printArea:Rectangle = null, options:PrintJobOptions = null, frameNum:int = 0):void;
	// Sends the added pages to the printer.
	function send():void;
	// Shows the print dialog; returns false if the user cancels.
	function start():Boolean;
}
// Options for PrintJob.addPage().
class PrintJobOptions {
	// Whether the page is printed as a bitmap instead of vectors.
	var printAsBitmap:Boolean;
	function PrintJobOptions(printAsBitmap:Boolean = false);
}
// Values for PrintJob.orientation.
class PrintJobOrientation {
	static const LANDSCAPE:String;
	static const PORTRAIT:String;
}
}
