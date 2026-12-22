// flash.display.as — display list classes.
// SplashCraft Actions panel data: ActionScript 3.0 API (original work, MIT OR Apache-2.0).
package flash.display {
// Anything that can be drawn with BitmapData.draw().
interface IBitmapDrawable {
}
// The base class of everything that can appear on the display list.
class DisplayObject extends EventDispatcher implements IBitmapDrawable {
	var accessibilityProperties:AccessibilityProperties;
	// Opacity, from 0 (transparent) to 1 (opaque).
	var alpha:Number;
	// How the object is composited with what is behind it.
	var blendMode:String;
	var blendShader:Shader;
	// Whether the object is drawn from a cached bitmap.
	var cacheAsBitmap:Boolean;
	// The array of bitmap filters applied to the object.
	var filters:Array;
	// The height in pixels, in the parent's coordinates.
	var height:Number;
	var loaderInfo:LoaderInfo;
	// A display object used as a mask for this one.
	var mask:DisplayObject;
	// The mouse x position in this object's coordinates.
	var mouseX:Number;
	// The mouse y position in this object's coordinates.
	var mouseY:Number;
	// The instance name.
	var name:String;
	var opaqueBackground:Object;
	// The container this object is in, or null.
	var parent:DisplayObjectContainer;
	// The top-most display object of the loaded SWF.
	var root:DisplayObject;
	// Rotation in degrees around the z axis.
	var rotation:Number;
	var rotationX:Number;
	var rotationY:Number;
	var rotationZ:Number;
	var scale9Grid:Rectangle;
	// Horizontal scale, where 1 is 100%.
	var scaleX:Number;
	// Vertical scale, where 1 is 100%.
	var scaleY:Number;
	var scaleZ:Number;
	var scrollRect:Rectangle;
	// The Stage, once the object is on the display list.
	var stage:Stage;
	// The object's matrix, colour transform and pixel bounds.
	var transform:Transform;
	// Whether the object is shown.
	var visible:Boolean;
	// The width in pixels, in the parent's coordinates.
	var width:Number;
	// The x position in the parent's coordinates.
	var x:Number;
	// The y position in the parent's coordinates.
	var y:Number;
	var z:Number;
	// Returns the bounding box relative to another object's coordinates.
	function getBounds(targetCoordinateSpace:DisplayObject):Rectangle;
	function getRect(targetCoordinateSpace:DisplayObject):Rectangle;
	// Converts a point from stage coordinates to this object's coordinates.
	function globalToLocal(point:Point):Point;
	function globalToLocal3D(point:Point):Vector3D;
	// Tells whether this object's bounds overlap another object's.
	function hitTestObject(obj:DisplayObject):Boolean;
	// Tells whether a stage point is over this object.
	function hitTestPoint(x:Number, y:Number, shapeFlag:Boolean = false):Boolean;
	function local3DToGlobal(point3d:Vector3D):Point;
	// Converts a point from this object's coordinates to stage coordinates.
	function localToGlobal(point:Point):Point;
	event added:Event;
	event addedToStage:Event;
	event enterFrame:Event;
	event exitFrame:Event;
	event frameConstructed:Event;
	event removed:Event;
	event removedFromStage:Event;
	event render:Event;
}
// A display object the user can interact with by mouse and keyboard.
class InteractiveObject extends DisplayObject {
	var accessibilityImplementation:AccessibilityImplementation;
	var contextMenu:ContextMenu;
	// Whether the object receives double-click events.
	var doubleClickEnabled:Boolean;
	var focusRect:Object;
	// Whether the object receives mouse events.
	var mouseEnabled:Boolean;
	var tabEnabled:Boolean;
	var tabIndex:int;
	function InteractiveObject();
	event click:MouseEvent;
	event clear:Event;
	event copy:Event;
	event cut:Event;
	event doubleClick:MouseEvent;
	event focusIn:FocusEvent;
	event focusOut:FocusEvent;
	event gesturePan:GestureEvent;
	event gestureRotate:TransformGestureEvent;
	event gestureSwipe:TransformGestureEvent;
	event gestureTwoFingerTap:GestureEvent;
	event gestureZoom:TransformGestureEvent;
	event keyDown:KeyboardEvent;
	event keyFocusChange:FocusEvent;
	event keyUp:KeyboardEvent;
	event mouseDown:MouseEvent;
	event mouseFocusChange:FocusEvent;
	event mouseMove:MouseEvent;
	event mouseOut:MouseEvent;
	event mouseOver:MouseEvent;
	event mouseUp:MouseEvent;
	event mouseWheel:MouseEvent;
	event paste:Event;
	event rollOut:MouseEvent;
	event rollOver:MouseEvent;
	event selectAll:Event;
	event tabChildrenChange:Event;
	event tabEnabledChange:Event;
	event tabIndexChange:Event;
	event textInput:TextEvent;
	event touchBegin:TouchEvent;
	event touchEnd:TouchEvent;
	event touchMove:TouchEvent;
	event touchOut:TouchEvent;
	event touchOver:TouchEvent;
	event touchRollOut:TouchEvent;
	event touchRollOver:TouchEvent;
	event touchTap:TouchEvent;
}
// A display object that holds child display objects.
class DisplayObjectContainer extends InteractiveObject {
	// Whether the children receive mouse events.
	var mouseChildren:Boolean;
	// The number of children.
	var numChildren:int;
	var tabChildren:Boolean;
	var textSnapshot:TextSnapshot;
	function DisplayObjectContainer();
	// Adds a child on top of the existing children.
	function addChild(child:DisplayObject):DisplayObject;
	// Adds a child at a given depth index.
	function addChildAt(child:DisplayObject, index:int):DisplayObject;
	function areInaccessibleObjectsUnderPoint(point:Point):Boolean;
	// Tells whether an object is this container or one of its descendants.
	function contains(child:DisplayObject):Boolean;
	// Returns the child at a depth index.
	function getChildAt(index:int):DisplayObject;
	// Returns the child with the given instance name.
	function getChildByName(name:String):DisplayObject;
	// Returns the depth index of a child.
	function getChildIndex(child:DisplayObject):int;
	function getObjectsUnderPoint(point:Point):Array;
	// Removes a child from the container.
	function removeChild(child:DisplayObject):DisplayObject;
	function removeChildAt(index:int):DisplayObject;
	// Moves a child to a new depth index.
	function setChildIndex(child:DisplayObject, index:int):void;
	function swapChildren(child1:DisplayObject, child2:DisplayObject):void;
	function swapChildrenAt(index1:int, index2:int):void;
}
// A container with its own vector drawing and no timeline.
class Sprite extends DisplayObjectContainer {
	// Whether the sprite acts like a button for hand cursor and keyboard.
	var buttonMode:Boolean;
	var dropTarget:DisplayObject;
	// The vector drawing surface of the sprite.
	var graphics:Graphics;
	var hitArea:Sprite;
	var soundTransform:SoundTransform;
	// Whether the hand cursor shows over a button-mode sprite.
	var useHandCursor:Boolean;
	function Sprite();
	// Lets the user drag the sprite with the mouse.
	function startDrag(lockCenter:Boolean = false, bounds:Rectangle = null):void;
	function startTouchDrag(touchPointID:int, lockCenter:Boolean = false, bounds:Rectangle = null):void;
	// Ends a drag started with startDrag().
	function stopDrag():void;
	function stopTouchDrag(touchPointID:int):void;
}
// A sprite with a timeline of frames.
class MovieClip extends Sprite {
	// The frame number of the playhead.
	var currentFrame:int;
	var currentFrameLabel:String;
	// The label at or before the current frame.
	var currentLabel:String;
	var currentLabels:Array;
	var currentScene:Scene;
	// Whether a button-mode clip moves through _up/_over/_down frames.
	var enabled:Boolean;
	var framesLoaded:int;
	var scenes:Array;
	// The number of frames in the clip.
	var totalFrames:int;
	var trackAsMenu:Boolean;
	function MovieClip();
	// Moves the playhead to a frame and plays from there.
	function gotoAndPlay(frame:Object, scene:String = null):void;
	// Moves the playhead to a frame and stops there.
	function gotoAndStop(frame:Object, scene:String = null):void;
	// Moves to the next frame and stops.
	function nextFrame():void;
	function nextScene():void;
	// Starts the playhead moving.
	function play():void;
	// Moves to the previous frame and stops.
	function prevFrame():void;
	function prevScene():void;
	// Stops the playhead.
	function stop():void;
}
// A lightweight display object with vector drawing only.
class Shape extends DisplayObject {
	// The vector drawing surface of the shape.
	var graphics:Graphics;
	function Shape();
}
// The vector drawing API of a Shape or Sprite.
class Graphics {
	// Fills subsequent drawing with a bitmap.
	function beginBitmapFill(bitmap:BitmapData, matrix:Matrix = null, repeat:Boolean = true, smooth:Boolean = false):void;
	// Fills subsequent drawing with a solid colour.
	function beginFill(color:uint, alpha:Number = 1.0):void;
	// Fills subsequent drawing with a gradient.
	function beginGradientFill(type:String, colors:Array, alphas:Array, ratios:Array, matrix:Matrix = null, spreadMethod:String = "pad", interpolationMethod:String = "rgb", focalPointRatio:Number = 0):void;
	function beginShaderFill(shader:Shader, matrix:Matrix = null):void;
	// Removes all drawing and resets the line style.
	function clear():void;
	// Draws a quadratic curve from the pen position to an anchor point.
	function curveTo(controlX:Number, controlY:Number, anchorX:Number, anchorY:Number):void;
	// Draws a circle.
	function drawCircle(x:Number, y:Number, radius:Number):void;
	function drawEllipse(x:Number, y:Number, width:Number, height:Number):void;
	function drawGraphicsData(graphicsData:Vector):void;
	function drawPath(commands:Vector, data:Vector, winding:String = "evenOdd"):void;
	// Draws a rectangle.
	function drawRect(x:Number, y:Number, width:Number, height:Number):void;
	// Draws a rectangle with rounded corners.
	function drawRoundRect(x:Number, y:Number, width:Number, height:Number, ellipseWidth:Number, ellipseHeight:Number = NaN):void;
	function drawTriangles(vertices:Vector, indices:Vector = null, uvtData:Vector = null, culling:String = "none"):void;
	// Closes and fills the shape begun with a begin...Fill() call.
	function endFill():void;
	function lineBitmapStyle(bitmap:BitmapData, matrix:Matrix = null, repeat:Boolean = true, smooth:Boolean = false):void;
	function lineGradientStyle(type:String, colors:Array, alphas:Array, ratios:Array, matrix:Matrix = null, spreadMethod:String = "pad", interpolationMethod:String = "rgb", focalPointRatio:Number = 0):void;
	function lineShaderStyle(shader:Shader, matrix:Matrix = null):void;
	// Sets the stroke used by later lineTo() and curveTo() calls.
	function lineStyle(thickness:Number = NaN, color:uint = 0, alpha:Number = 1.0, pixelHinting:Boolean = false, scaleMode:String = "normal", caps:String = null, joints:String = null, miterLimit:Number = 3):void;
	// Draws a straight line from the pen position to a point.
	function lineTo(x:Number, y:Number):void;
	// Moves the pen to a point without drawing.
	function moveTo(x:Number, y:Number):void;
}
// A display object that shows a BitmapData image.
class Bitmap extends DisplayObject {
	// The image shown.
	var bitmapData:BitmapData;
	var pixelSnapping:String;
	// Whether the image is smoothed when scaled.
	var smoothing:Boolean;
	function Bitmap(bitmapData:BitmapData = null, pixelSnapping:String = "auto", smoothing:Boolean = false);
}
// A rectangle of 32-bit pixels that can be drawn into and manipulated.
class BitmapData implements IBitmapDrawable {
	var height:int;
	var rect:Rectangle;
	var transparent:Boolean;
	var width:int;
	// Makes a bitmap filled with a colour (ARGB if transparent).
	function BitmapData(width:int, height:int, transparent:Boolean = true, fillColor:uint = 0xFFFFFFFF);
	function applyFilter(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, filter:BitmapFilter):void;
	function clone():BitmapData;
	function colorTransform(rect:Rectangle, colorTransform:ColorTransform):void;
	function compare(otherBitmapData:BitmapData):Object;
	function copyChannel(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, sourceChannel:uint, destChannel:uint):void;
	// Copies a rectangle of pixels from another bitmap.
	function copyPixels(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, alphaBitmapData:BitmapData = null, alphaPoint:Point = null, mergeAlpha:Boolean = false):void;
	// Frees the bitmap's memory.
	function dispose():void;
	// Renders a display object or bitmap into this bitmap.
	function draw(source:IBitmapDrawable, matrix:Matrix = null, colorTransform:ColorTransform = null, blendMode:String = null, clipRect:Rectangle = null, smoothing:Boolean = false):void;
	function fillRect(rect:Rectangle, color:uint):void;
	function floodFill(x:int, y:int, color:uint):void;
	function generateFilterRect(sourceRect:Rectangle, filter:BitmapFilter):Rectangle;
	function getColorBoundsRect(mask:uint, color:uint, findColor:Boolean = true):Rectangle;
	// Returns the RGB value of a pixel.
	function getPixel(x:int, y:int):uint;
	// Returns the ARGB value of a pixel.
	function getPixel32(x:int, y:int):uint;
	function getPixels(rect:Rectangle):ByteArray;
	function getVector(rect:Rectangle):Vector;
	function histogram(hRect:Rectangle = null):Vector;
	function hitTest(firstPoint:Point, firstAlphaThreshold:uint, secondObject:Object, secondBitmapDataPoint:Point = null, secondAlphaThreshold:uint = 1):Boolean;
	function lock():void;
	function merge(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, redMultiplier:uint, greenMultiplier:uint, blueMultiplier:uint, alphaMultiplier:uint):void;
	function noise(randomSeed:int, low:uint = 0, high:uint = 255, channelOptions:uint = 7, grayScale:Boolean = false):void;
	function paletteMap(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, redArray:Array = null, greenArray:Array = null, blueArray:Array = null, alphaArray:Array = null):void;
	function perlinNoise(baseX:Number, baseY:Number, numOctaves:uint, randomSeed:int, stitch:Boolean, fractalNoise:Boolean, channelOptions:uint = 7, grayScale:Boolean = false, offsets:Array = null):void;
	function pixelDissolve(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, randomSeed:int = 0, numPixels:int = 0, fillColor:uint = 0):int;
	function scroll(x:int, y:int):void;
	// Sets the RGB value of a pixel.
	function setPixel(x:int, y:int, color:uint):void;
	// Sets the ARGB value of a pixel.
	function setPixel32(x:int, y:int, color:uint):void;
	function setPixels(rect:Rectangle, inputByteArray:ByteArray):void;
	function setVector(rect:Rectangle, inputVector:Vector):void;
	function threshold(sourceBitmapData:BitmapData, sourceRect:Rectangle, destPoint:Point, operation:String, threshold:uint, color:uint = 0, mask:uint = 0xFFFFFFFF, copySource:Boolean = false):uint;
	function unlock(changeRect:Rectangle = null):void;
}
// Loads a SWF or image file and displays it as its only child.
class Loader extends DisplayObjectContainer {
	// The root of the loaded SWF or the loaded image.
	var content:DisplayObject;
	// Information and load events for the content being loaded.
	var contentLoaderInfo:LoaderInfo;
	var uncaughtErrorEvents:UncaughtErrorEvents;
	function Loader();
	function close():void;
	// Starts loading a SWF or image from a URL.
	function load(request:URLRequest, context:LoaderContext = null):void;
	function loadBytes(bytes:ByteArray, context:LoaderContext = null):void;
	// Removes the loaded content.
	function unload():void;
	function unloadAndStop(gc:Boolean = true):void;
}
// Information about a loaded SWF or image, and the events of its loading.
class LoaderInfo extends EventDispatcher {
	var actionScriptVersion:uint;
	var applicationDomain:ApplicationDomain;
	var bytes:ByteArray;
	// The number of bytes loaded so far.
	var bytesLoaded:uint;
	// The total size of the file in bytes.
	var bytesTotal:uint;
	var childAllowsParent:Boolean;
	var childSandboxBridge:Object;
	var content:DisplayObject;
	var contentType:String;
	var frameRate:Number;
	var height:int;
	var isURLInaccessible:Boolean;
	var loader:Loader;
	var loaderURL:String;
	// The FlashVars and query-string variables passed to the SWF.
	var parameters:Object;
	var parentAllowsChild:Boolean;
	var parentSandboxBridge:Object;
	var sameDomain:Boolean;
	var sharedEvents:EventDispatcher;
	var swfVersion:uint;
	var uncaughtErrorEvents:UncaughtErrorEvents;
	// The URL of the loaded file.
	var url:String;
	var width:int;
	static function getLoaderInfoByDefinition(object:Object):LoaderInfo;
	event complete:Event;
	event httpStatus:HTTPStatusEvent;
	event init:Event;
	event ioError:IOErrorEvent;
	event open:Event;
	event progress:ProgressEvent;
	event unload:Event;
}
// The root of the display list: the whole drawing area of the player.
class Stage extends DisplayObjectContainer {
	// How the stage is aligned in the player window.
	var align:String;
	var colorCorrection:String;
	var colorCorrectionSupport:String;
	// Whether the stage is normal, full screen or full screen interactive.
	var displayState:String;
	// The object with keyboard focus.
	var focus:InteractiveObject;
	// The frame rate in frames per second.
	var frameRate:Number;
	var fullScreenHeight:uint;
	var fullScreenSourceRect:Rectangle;
	var fullScreenWidth:uint;
	// The rendering quality.
	var quality:String;
	// How the movie scales when the player window is resized.
	var scaleMode:String;
	var showDefaultContextMenu:Boolean;
	var stageFocusRect:Boolean;
	// The height of the stage in pixels.
	var stageHeight:int;
	var stageVideos:Vector;
	// The width of the stage in pixels.
	var stageWidth:int;
	var wmodeGPU:Boolean;
	// Asks for a render event before the next screen update.
	function invalidate():void;
	function isFocusInaccessible():Boolean;
	event fullScreen:FullScreenEvent;
	event mouseLeave:Event;
	event resize:Event;
	event stageVideoAvailability:StageVideoAvailabilityEvent;
}
// A button symbol with up, over, down and hit states.
class SimpleButton extends InteractiveObject {
	var downState:DisplayObject;
	// Whether the button responds to the mouse.
	var enabled:Boolean;
	var hitTestState:DisplayObject;
	var overState:DisplayObject;
	var soundTransform:SoundTransform;
	var trackAsMenu:Boolean;
	var upState:DisplayObject;
	var useHandCursor:Boolean;
	function SimpleButton(upState:DisplayObject = null, overState:DisplayObject = null, downState:DisplayObject = null, hitTestState:DisplayObject = null);
}
// A frame label: its name and frame number.
class FrameLabel {
	var frame:int;
	var name:String;
	function FrameLabel(name:String, frame:int);
}
// A scene of the main timeline: its name, labels and frame count.
class Scene {
	var labels:Array;
	var name:String;
	var numFrames:int;
	function Scene(name:String, labels:Array, numFrames:int);
}
// Values for Stage.align.
class StageAlign {
	static const BOTTOM:String;
	static const BOTTOM_LEFT:String;
	static const BOTTOM_RIGHT:String;
	static const LEFT:String;
	static const RIGHT:String;
	static const TOP:String;
	static const TOP_LEFT:String;
	static const TOP_RIGHT:String;
}
// Values for Stage.scaleMode.
class StageScaleMode {
	static const EXACT_FIT:String;
	static const NO_BORDER:String;
	static const NO_SCALE:String;
	static const SHOW_ALL:String;
}
// Values for Stage.quality.
class StageQuality {
	static const BEST:String;
	static const HIGH:String;
	static const LOW:String;
	static const MEDIUM:String;
}
// Values for Stage.displayState.
class StageDisplayState {
	static const FULL_SCREEN:String;
	static const FULL_SCREEN_INTERACTIVE:String;
	static const NORMAL:String;
}
// Values for DisplayObject.blendMode.
class BlendMode {
	static const ADD:String;
	static const ALPHA:String;
	static const DARKEN:String;
	static const DIFFERENCE:String;
	static const ERASE:String;
	static const HARDLIGHT:String;
	static const INVERT:String;
	static const LAYER:String;
	static const LIGHTEN:String;
	static const MULTIPLY:String;
	static const NORMAL:String;
	static const OVERLAY:String;
	static const SCREEN:String;
	static const SHADER:String;
	static const SUBTRACT:String;
}
// Values for the scaleMode parameter of Graphics.lineStyle().
class LineScaleMode {
	static const HORIZONTAL:String;
	static const NONE:String;
	static const NORMAL:String;
	static const VERTICAL:String;
}
// Line cap styles for Graphics.lineStyle().
class CapsStyle {
	static const NONE:String;
	static const ROUND:String;
	static const SQUARE:String;
}
// Line join styles for Graphics.lineStyle().
class JointStyle {
	static const BEVEL:String;
	static const MITER:String;
	static const ROUND:String;
}
// Gradient types for gradient fills and lines.
class GradientType {
	static const LINEAR:String;
	static const RADIAL:String;
}
// How a gradient fills the area beyond its ends.
class SpreadMethod {
	static const PAD:String;
	static const REFLECT:String;
	static const REPEAT:String;
}
// Colour interpolation methods for gradients.
class InterpolationMethod {
	static const LINEAR_RGB:String;
	static const RGB:String;
}
// Values for Bitmap.pixelSnapping.
class PixelSnapping {
	static const ALWAYS:String;
	static const AUTO:String;
	static const NEVER:String;
}
// A SWF of ActionScript 1.0 or 2.0 loaded into an ActionScript 3.0 movie.
class AVM1Movie extends DisplayObject {
	function AVM1Movie();
}
// A Pixel Bender shader for fills, filters and blend modes.
class Shader {
	var byteCode:ByteArray;
	var data:ShaderData;
	var precisionHint:String;
	function Shader(code:ByteArray = null);
}
}
