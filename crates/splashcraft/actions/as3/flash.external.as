// flash.external.as — communication with the SWF's container (JavaScript in the browser).
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.external {
// Calls JavaScript in the HTML page and lets JavaScript call ActionScript.
class ExternalInterface {
	// Whether the container supports ExternalInterface.
	static var available:Boolean;
	static var marshallExceptions:Boolean;
	// The id or name of the object or embed tag holding the SWF.
	static var objectID:String;
	// Makes an ActionScript function callable from JavaScript under a name.
	static function addCallback(functionName:String, closure:Function):void;
	// Calls a JavaScript function in the container and returns its result.
	static function call(functionName:String, ...arguments):*;
}
}
