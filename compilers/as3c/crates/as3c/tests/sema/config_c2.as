config namespace FOO;
FOO const a = 1;
FOO const b = FOO::a + 2;
FOO var c = 3;
FOO const d;
FOO const e = Math.random();
FOO const a = 5;
namespace FOO;
FOO::b function f() {}
function g() { FOO const h = 1; config namespace BAR; }
class C { FOO const k = 1; }
var t = FOO::b * 2 > 5 && !FOO::a;
var u = FOO::a << 3 | 1;
var v = "s" + FOO::a;
var s2 = FOO::a == 1 ? 1 : 2;
