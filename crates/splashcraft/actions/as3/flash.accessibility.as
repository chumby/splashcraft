// flash.accessibility.as — screen reader support.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.accessibility {
// Communication with screen readers.
class Accessibility {
	// Whether a screen reader is running.
	static var active:Boolean;
	// Tells screen readers that accessibility properties have changed.
	static function updateProperties():void;
}
// Accessibility settings of a display object, such as its name and description.
class AccessibilityProperties {
	var description:String;
	var forceSimple:Boolean;
	// The name a screen reader speaks for the object.
	var name:String;
	var noAutoLabeling:Boolean;
	var shortcut:String;
	var silent:Boolean;
	function AccessibilityProperties();
}
// The base class for custom accessibility implementations of components.
class AccessibilityImplementation {
	var errno:uint;
	var stub:Boolean;
	function AccessibilityImplementation();
	function accDoDefaultAction(childID:uint):void;
	function accLocation(childID:uint):*;
	function accSelect(operation:uint, childID:uint):void;
	function get_accDefaultAction(childID:uint):String;
	function get_accFocus():uint;
	function get_accName(childID:uint):String;
	function get_accRole(childID:uint):uint;
	function get_accSelection():Array;
	function get_accState(childID:uint):uint;
	function get_accValue(childID:uint):String;
	function getChildIDArray():Array;
	function isLabeledBy(labelBounds:Rectangle):Boolean;
}
}
