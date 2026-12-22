break;
continue;
lbl: lbl: for (;;) { break lbl; continue lbl; break nothere; }
return;
function f() { return this; }
static var s:int;
public var pub:int;
private var pr:int;
namespace ns1;
namespace ns1;
use namespace nsUnknown;
use namespace ns1;
ns1 var a:int;
var b:int; var b:String;
function g() {} function g() {}
switch (1) { default: break; default: break; }
super.foo();
class K { static function sf() { super.x; } function K() { return; super(); } }
dynamic var d:int;
final var fi:int;
override var ov:int;
var q = function named() { return named; };
with ({a:1}) { var w = a; }
try { throw 1 } catch (e:Error) { } catch (e2) { } finally { }
x.y.z = 1;
[1,2,3]; ({a:1, b:2});
new Vector.<int>();
for each (var k in [1]) {}
for (var kk in {}) {}
do { } while (false);
while (false) { break; }
if (true) {} else {}
if (false) {}
