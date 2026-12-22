CONFIG::debug function dbg():void {}
CONFIG::release function rel():void {}
CONFIG::debug { var a:int = 1; }
CONFIG::release { var a:int = 2; }
var x = CONFIG::debug;
var y = CONFIG::num + 1;
var z = CONFIG::str;
var arr = [1, CONFIG::debug, 2];
var obj = {a: CONFIG::num};
if (CONFIG::debug) trace("x");
CONFIG::undefinedOne var q:int;
var w = CONFIG::missing;
