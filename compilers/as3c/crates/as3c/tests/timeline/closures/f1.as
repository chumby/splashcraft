var outer:int = 1;
addEventListener("enterFrame", function(e:Event):void { var inner:int = outer; function g():void { var deep:int; } g(); });
var f2:Function = function():void { var x:int; };
function named():void { var y:int; var z:Function = function():void { var w:int; }; }
import flash.events.Event;

