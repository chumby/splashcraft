// JSFL prelude: the fl, FLfile and document objects, built from snapshots the host computes
// (see snapshot.rs). Natives: __read, __write, __exists, __createFolder, __trace,
// __clearOutput, __output, __open, __snapshot, __close.

// escape and unescape (ECMAScript Annex B, which legacy 5.5's scripts use; Boa lacks them).
if (typeof escape === "undefined") {
  var escape = function (str) {
    str = String(str);
    var out = "";
    for (var i = 0; i < str.length; i++) {
      var c = str.charAt(i), n = str.charCodeAt(i);
      if (/[A-Za-z0-9@*_+\-.\/]/.test(c)) out += c;
      else if (n < 256) out += "%" + (n < 16 ? "0" : "") + n.toString(16).toUpperCase();
      else out += "%u" + ("000" + n.toString(16).toUpperCase()).slice(-4);
    }
    return out;
  };
  var unescape = function (str) {
    return String(str).replace(/%u([0-9A-Fa-f]{4})|%([0-9A-Fa-f]{2})/g, function (m, u, b) {
      return String.fromCharCode(parseInt(u || b, 16));
    });
  };
}

var FLfile = (function () {
  function info(uri) { var i = __fileInfo(String(uri)); return i === null ? null : JSON.parse(i); }
  // Legacy 5.5's dates: the seconds since 1970 as hexadecimal text.
  function hex(n) { var h = Number(n).toString(16).toUpperCase(); while (h.length < 8) h = "0" + h; return h; }
  return {
    read: function (uri) { return __read(String(uri)); },
    write: function (uri, text, mode) { return __write(String(uri), String(text), mode ? String(mode) : ""); },
    exists: function (uri) { return __exists(String(uri)); },
    createFolder: function (uri) { return __createFolder(String(uri)); },
    // A folder's names (files and folders; "files" or "directories" for one kind); a last
    // part with * or ? filters them.
    listFolder: function (uri, which) {
      var r = __listFolder(String(uri), which ? String(which) : "");
      return r === null ? [] : JSON.parse(r);
    },
    copy: function (from, to) { return __copy(String(from), String(to)); },
    remove: function (uri) { return __remove(String(uri)); },
    getSize: function (uri) { var i = info(uri); return i ? i.size : 0; },
    // R read-only, H hidden, D folder (legacy 5.5's letters).
    getAttributes: function (uri) {
      var i = info(uri);
      return i ? (i.readOnly ? "R" : "") + (i.hidden ? "H" : "") + (i.isDir ? "D" : "") : "";
    },
    setAttributes: function (uri, attrs) { return __setAttributes(String(uri), String(attrs)); },
    getModificationDate: function (uri) { var i = info(uri); return i ? hex(i.modified) : "00000000"; },
    getModificationDateObj: function (uri) { var i = info(uri); return new Date(i ? i.modified * 1000 : 0); },
    getCreationDate: function (uri) { var i = info(uri); return i ? hex(i.created) : "00000000"; },
    getCreationDateObj: function (uri) { var i = info(uri); return new Date(i ? i.created * 1000 : 0); },
    uriToPlatformPath: function (uri) { return __uriToPath(String(uri)); },
    platformPathToURI: function (path) { return __pathToUri(String(path)); }
  };
})();

var fl = (function () {
  var documents = [];
  var current = null;
  // fl.addEventListener's listeners: {type: [{id, fn}]} (events.rs has the ids: another script
  // can have removed one).
  var listeners = {}, listening = false, firing = false;
  var EVENTS = ["documentNew", "documentOpened", "documentClosed", "mouseMove",
    "documentChanged", "layerChanged", "frameChanged"];
  // Calls a type's listeners (one that throws doesn't stop the others or the script, and
  // nothing is said of it). What a listener does calls none.
  function fire(type) {
    if (firing) return;
    var l = (listeners[type] || []).filter(function (x) { return __listening(x.id); });
    firing = true;
    for (var i = 0; i < l.length; i++) { try { l[i].fn(); } catch (e) {} }
    firing = false;
  }
  // Legacy 5.5 never tells of a layer without the frame.
  function fireLayer() { fire("layerChanged"); fire("frameChanged"); }
  // `doc` (null: none left) becomes current.
  function makeCurrent(doc) {
    var was = current;
    current = doc;
    if (doc !== was) { fire("documentChanged"); fireLayer(); }
  }
  // The calls that tell of a layer whether it is another one or not, and how often.
  var LAYER_CALLS = { setCurrentLayer: 1, addNewLayer: 1, setSelectedLayers: 1, deleteLayer: 2,
    convertToSymbol: 1, addNewScene: 1, reorderLayer: 0 };
  function appSetting(name, v) {
    var r = JSON.parse(__appSetting(name, v === undefined ? "null" : JSON.stringify(v)));
    if (r && typeof r == "object" && !(r instanceof Array) && r.error) throw new Error(r.error);
    return r;
  }

  // Copies a snapshot's values onto an object kept between edits (so objects a script holds
  // stay current): old data properties go, methods and accessors stay; `hidden` names are
  // stored as non-enumerable "__name" properties (an accessor reads them).
  // A live object's accessors must stay where they are among its properties: boa (0.21 and
  // 0.22) remembers where `o.p = v` found the setter but with the object's layout after the
  // setter ran, so the next assignment there took another property's value for the setter.
  // Properties keep their places, then: one the source has is assigned, not deleted first, and
  // one that's gone from an object with accessors stays, undefined and not listed.
  function copyInto(target, src, skip, hidden) {
    var live = !!target.__live;
    for (var k in target) {
      if (!Object.prototype.hasOwnProperty.call(target, k)) continue;
      var d = Object.getOwnPropertyDescriptor(target, k);
      if (!d || d.get || d.set || typeof d.value === "function") continue;
      // (What's skipped, the caller sets: a frame's elements were no longer listed.)
      if (k in src && !(hidden && hidden[k])) continue;
      if (live) {
        Object.defineProperty(target, k, { value: undefined, writable: true, configurable: true, enumerable: false });
        setHidden(target, "__gone_" + k, true);
      } else delete target[k];
    }
    for (var n in src) {
      if (skip && skip[n]) continue;
      if (hidden && hidden[n]) setHidden(target, "__" + n, src[n]);
      else if (target["__gone_" + n]) {
        Object.defineProperty(target, n, { value: src[n], writable: true, configurable: true, enumerable: true });
        target["__gone_" + n] = false;
      } else target[n] = src[n];
    }
    // A live property the source no longer has (a text field's accessibility after its
    // type changed) reads undefined again.
    if (hidden) for (var h in hidden) if (!(h in src) && ("__" + h) in target) {
      if (live) target["__" + h] = undefined; else delete target["__" + h];
    }
    return target;
  }

  // fl.drawingLayer: a preview an extensible tool draws on the stage (tool.rs), and paths
  // drawn with the toolbar's stroke and fill (makeShape).
  function draw(op, args) {
    var list = [];
    for (var i = 0; i < args.length; i++) list.push(args[i]);
    __draw(op, JSON.stringify(list));
  }
  // A cubic (pixels) as legacy 5.5's path.addCubicCurve splits it:
  // points cut to whole twips, then halved until the third difference is under 256 twips both
  // ways, each piece with the control point p0 + 1.5 (c1 - p0); or until the quadratic whose
  // control point is where the end tangents cross passes within 2 twips of the cubic's middle.
  // A piece with its control points within 2 twips of the chord is a line.
  function cubicQuads(points) {
    var out = [];
    var px = function (v) { return Math.floor(v + 0.5) / 20; };
    var sixteenth = function (v) { return Math.floor(v * 16) / 16; };
    function cross(a, b, c, d) {
      var u = a[0] === b[0] && a[1] === b[1] ? c : b, v = c[0] === d[0] && c[1] === d[1] ? b : c;
      var ux = u[0] - a[0], uy = u[1] - a[1], vx = d[0] - v[0], vy = d[1] - v[1];
      var k = ux * vy - uy * vx;
      if (!k) return c;
      var t = ((d[0] - a[0]) * vy - (d[1] - a[1]) * vx) / k;
      return [a[0] + t * ux, a[1] + t * uy];
    }
    // How far the quadratic a q d passes from p.
    function distance(p, a, q, d) {
      function at(t) {
        var u = 1 - t;
        return Math.hypot(u * u * a[0] + 2 * u * t * q[0] + t * t * d[0] - p[0],
          u * u * a[1] + 2 * u * t * q[1] + t * t * d[1] - p[1]);
      }
      var best = 0;
      for (var i = 1; i <= 64; i++) if (at(i / 64) < at(best / 64)) best = i;
      var lo = Math.max(0, best - 1) / 64, hi = Math.min(64, best + 1) / 64;
      for (i = 0; i < 40; i++) {
        var m = lo + (hi - lo) / 3, n = hi - (hi - lo) / 3;
        if (at(m) < at(n)) hi = n; else lo = m;
      }
      return at((lo + hi) / 2);
    }
    function straight(a, b, c, d) {
      var x = d[0] - a[0], y = d[1] - a[1], l = Math.hypot(x, y);
      return [b, c].every(function (p) {
        var h = p[0] - a[0], v = p[1] - a[1];
        return (l ? Math.abs(h * y - v * x) / l : Math.hypot(h, v)) < 2;
      });
    }
    function mid(p, q) { return [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2]; }
    function go(a, b, c, d, depth) {
      function put(q) { out.push([px(a[0]), px(a[1]), px(q[0]), px(q[1]), px(d[0]), px(d[1])]); }
      if (straight(a, b, c, d)) { out.push([px(a[0]), px(a[1]), px(d[0]), px(d[1])]); return; }
      var third = Math.max.apply(null, [0, 1].map(function (i) {
        return Math.abs(d[i] - 3 * c[i] + 3 * b[i] - a[i]);
      }));
      // Also what isn't a number, which never gets smaller.
      if (!(third >= 256) || depth > 24) {
        put([0, 1].map(function (i) {
          var p = sixteenth(a[i]);
          return p + 1.5 * (sixteenth(b[i]) - p);
        }));
        return;
      }
      var ab = mid(a, b), bc = mid(b, c), cd = mid(c, d), abc = mid(ab, bc), bcd = mid(bc, cd), m = mid(abc, bcd);
      var x = cross(a, b, c, d);
      var point = (a[0] === b[0] && a[1] === b[1]) || (c[0] === d[0] && c[1] === d[1]);
      if (point || distance(m, a, x, d) < 2) { put(x); return; }
      go(a, ab, abc, m, depth + 1);
      go(m, bcd, cd, d, depth + 1);
    }
    var p = points.map(function (q) {
      return q.map(function (v) { v = Number(v) * 20; return Math.trunc(v + (v < 0 ? -1e-6 : 1e-6)); });
    });
    go(p[0], p[1], p[2], p[3], 0);
    return out;
  }
  var drawingLayer = {
    beginDraw: function () { draw("beginDraw", []); },
    endDraw: function () { draw("endDraw", []); },
    beginFrame: function () { draw("beginFrame", []); },
    endFrame: function () { draw("endFrame", []); },
    setColor: function (c) { draw("setColor", [c]); },
    moveTo: function (x, y) { draw("moveTo", [Number(x), Number(y)]); },
    lineTo: function (x, y) { draw("lineTo", [Number(x), Number(y)]); },
    curveTo: function (cx, cy, x, y) { draw("curveTo", [Number(cx), Number(cy), Number(x), Number(y)]); },
    cubicCurveTo: function (c1x, c1y, c2x, c2y, x, y) {
      draw("cubicCurveTo", [Number(c1x), Number(c1y), Number(c2x), Number(c2y), Number(x), Number(y)]);
    },
    drawPath: function (path) { if (path && path.__draw) path.__draw(); },
    // Not available, as the manual says: legacy 5.5's do nothing either.
    setFill: function () {}, setStroke: function () {},
    newPath: function () {
      // Segments: [x0, y0, x1, y1] lines, [x0, y0, cx, cy, x1, y1] quadratic curves.
      var segs = [], last = null, first = null, pts = 0;
      // A curve's start: a point, with a line to it from a last point elsewhere.
      function start(x, y) {
        if (last && last[0] === x && last[1] === y) return;
        if (last) segs.push([last[0], last[1], x, y]);
        else first = [x, y];
        last = [x, y];
        pts++;
      }
      var path = {
        addPoint: function (x, y) {
          var p = [Number(x), Number(y)];
          if (last) segs.push([last[0], last[1], p[0], p[1]]);
          else first = p;
          last = p;
          pts++;
        },
        addCurve: function (x0, y0, cx, cy, x1, y1) {
          start(Number(x0), Number(y0));
          segs.push([Number(x0), Number(y0), Number(cx), Number(cy), Number(x1), Number(y1)]);
          last = [Number(x1), Number(y1)];
          pts += 2;
        },
        // A cubic as the quadratics legacy 5.5 makes of it (cubicQuads).
        addCubicCurve: function (x0, y0, c1x, c1y, c2x, c2y, x1, y1) {
          start(Number(x0), Number(y0));
          cubicQuads([[x0, y0], [c1x, c1y], [c2x, c2y], [x1, y1]]).forEach(function (g) {
            segs.push(g);
            pts += g.length === 4 ? 1 : 2;
          });
          last = [Number(x1), Number(y1)];
        },
        close: function () {
          if (first && last && (first[0] !== last[0] || first[1] !== last[1])) {
            segs.push([last[0], last[1], first[0], first[1]]);
            last = first;
            pts++;
          }
        },
        clear: function () { segs = []; last = null; first = null; pts = 0; },
        newContour: function () { last = null; first = null; pts = 0; },
        makeShape: function (noFill, noStroke) {
          if (!current) return;
          edit(current, "makePath", [segs, !!noFill, !!noStroke]);
        }
      };
      Object.defineProperty(path, "nPts", { get: function () { return pts; } });
      setHidden(path, "__draw", function () {
        var at = null;
        for (var i = 0; i < segs.length; i++) {
          var g = segs[i];
          if (!at || at[0] !== g[0] || at[1] !== g[1]) drawingLayer.moveTo(g[0], g[1]);
          if (g.length === 4) drawingLayer.lineTo(g[2], g[3]);
          else drawingLayer.curveTo(g[2], g[3], g[4], g[5]);
          at = [g[g.length - 2], g[g.length - 1]];
        }
      });
      return path;
    }
  };

  // fl.tools: an extensible tool's pointer, keys and settings (tool.rs).
  function toolsCall(op, v) { return JSON.parse(__tools(op, JSON.stringify(v === undefined ? null : v))); }
  var activeTool = {};
  ["setToolName", "setIcon", "setMenuString", "setToolTip", "setOptionsFile", "setPI",
    "showTransformHandles"].forEach(function (op) {
    setHidden(activeTool, op, function (v) { toolsCall(op, v); });
  });
  // A control of the tool's Property inspector shown or hidden, enabled or greyed (Properties
  // follows a shape inspector's "fill" and "stroke").
  ["showPIControl", "enablePIControl"].forEach(function (op) {
    setHidden(activeTool, op, function (control, on) {
      toolsCall(op, [String(control), on === undefined ? true : !!on]);
    });
  });
  // The tool's place in the Tools panel (the app sets it), its depth in a pop-up menu
  // (SplashCraft has none: 0) and -1: the script sets the icon (the manual).
  Object.defineProperty(activeTool, "position", { enumerable: true, get: function () { return toolsCall("position"); } });
  Object.defineProperty(activeTool, "depth", { enumerable: true, get: function () { return 0; } });
  Object.defineProperty(activeTool, "iconID", { enumerable: true, get: function () { return -1; } });
  // The tool and its options (SplashCraft extensions, jsfl-gaps A14/A15).
  function toolOption(name, v) {
    var r = JSON.parse(__toolOption(name, JSON.stringify(v === undefined ? null : v)));
    if (r && r.error) throw new Error(name + ": " + r.error);
    return r;
  }
  var tools = {
    activeTool: activeTool,
    toolObjs: [activeTool],
    get activeToolName() { return toolOption("tool"); },
    get brushSize() { return toolOption("brushSize"); },
    set brushSize(v) { toolOption("brushSize", Number(v)); },
    get brushShape() { return toolOption("brushShape"); },
    set brushShape(v) { toolOption("brushShape", String(v)); },
    get eraserSize() { return toolOption("eraserSize"); },
    set eraserSize(v) { toolOption("eraserSize", Number(v)); },
    get eraserShape() { return toolOption("eraserShape"); },
    set eraserShape(v) { toolOption("eraserShape", String(v)); },
    get eraserMode() { return toolOption("eraserMode"); },
    set eraserMode(v) { toolOption("eraserMode", String(v)); },
    get lockFill() { return toolOption("lockFill"); },
    set lockFill(v) { toolOption("lockFill", !!v); },
    get gapSize() { return toolOption("gapSize"); },
    set gapSize(v) { toolOption("gapSize", String(v)); },
    // Objects: a copy to read; assign an object (or part of one) to change them.
    get primitiveOptions() { return toolOption("primitiveOptions"); },
    set primitiveOptions(v) { toolOption("primitiveOptions", v); },
    get shapeOptions() { return toolOption("shapeOptions"); },
    set shapeOptions(v) { toolOption("shapeOptions", v); },
    get polystarOptions() { return toolOption("polystarOptions"); },
    set polystarOptions(v) { toolOption("polystarOptions", v); },
    get lassoPolygonMode() { return toolOption("lassoPolygonMode"); },
    set lassoPolygonMode(v) { toolOption("lassoPolygonMode", !!v); },
    getKeyDown: function () { return toolsCall("input").key; },
    setCursor: function (n) { toolsCall("setCursor", Number(n)); },
    setCreatingBbox: function () {},
    snapPoint: function (p) {
      return toolsCall("snapPoint", { doc: current ? current.__index : null, x: Number(p.x), y: Number(p.y) });
    },
    // The point p2 moved to the nearest 45° line through p1.
    constrainPoint: function (p1, p2) {
      var dx = p2.x - p1.x, dy = p2.y - p1.y;
      var a = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
      var r = Math.sqrt(dx * dx + dy * dy) * Math.cos(Math.atan2(dy, dx) - a);
      return { x: p1.x + r * Math.cos(a), y: p1.y + r * Math.sin(a) };
    }
  };
  ["penLoc", "penDownLoc", "mouseIsDown", "shiftIsDown", "altIsDown", "ctlIsDown"].forEach(function (k) {
    Object.defineProperty(tools, k, { enumerable: true, get: function () { return toolsCall("input")[k]; } });
  });

  // fl.Math.
  var flMath = {
    pointDistance: function (p, q) { var dx = p.x - q.x, dy = p.y - q.y; return Math.sqrt(dx * dx + dy * dy); },
    concatMatrix: function (m, n) {
      return { a: m.a * n.a + m.b * n.c, b: m.a * n.b + m.b * n.d,
        c: m.c * n.a + m.d * n.c, d: m.c * n.b + m.d * n.d,
        tx: m.tx * n.a + m.ty * n.c + n.tx, ty: m.tx * n.b + m.ty * n.d + n.ty };
    },
    invertMatrix: function (m) {
      var det = m.a * m.d - m.b * m.c;
      if (!det) return { a: 1, b: 0, c: 0, d: 1, tx: 0, ty: 0 };
      return { a: m.d / det, b: -m.b / det, c: -m.c / det, d: m.a / det,
        tx: (m.c * m.ty - m.d * m.tx) / det, ty: (m.b * m.tx - m.a * m.ty) / det };
    }
  };

  function setHidden(o, name, v) {
    Object.defineProperty(o, name, { value: v, writable: true, configurable: true, enumerable: false });
  }

  // XMLUI dialogs (xmlui.rs): the host shows them; handlers run here between events.
  function xmlPanel(src, isString) { return JSON.parse(__xmlPanel(String(src), !!isString)); }
  function xmluiCall(op, name, v) {
    return JSON.parse(__xmlui(op, name === undefined ? "" : String(name),
      JSON.stringify(v === undefined ? null : v)));
  }
  var xmlui = {
    accept: function () { xmluiCall("accept"); },
    cancel: function () { xmluiCall("cancel"); },
    get: function (name) { return xmluiCall("get", name); },
    set: function (name, v) { xmluiCall("set", name, String(v)); },
    getEnabled: function (id) { return xmluiCall("getEnabled", id); },
    setEnabled: function (id, on) { xmluiCall("setEnabled", id, !!on); },
    getVisible: function (id) { return xmluiCall("getVisible", id); },
    setVisible: function (id, on) { xmluiCall("setVisible", id, !!on); },
    getControlItemElement: function (name) { return xmluiCall("getItem", name); },
    setControlItemElement: function (name, item) {
      xmluiCall("setItem", name, { label: String(item.label), value: String(item.value) });
    },
    setControlItemElements: function (name, items) {
      var list = [];
      for (var i = 0; i < items.length; i++) list.push({ label: String(items[i].label), value: String(items[i].value) });
      xmluiCall("setItems", name, list);
    }
  };

  // An editing method: the request goes to the host, then the document's objects are
  // brought up to date.
  // `jsfl`: the call as a script would write it, for its History step (none: it can't be
  // written down).
  // `symbol`: run the op on that library symbol's timeline (as if it were edited), the
  // edited timeline and selection put back after (another symbol's frames).
  var renaming = false;
  // A method made of several edits: its name and number, for its one History step.
  var oneStep = null, oneSteps = 0;
  function edit(doc, op, args, jsfl, symbol) {
    var list = [];
    for (var i = 0; i < args.length; i++) list.push(args[i]);
    var req = { op: op, args: list, objectDrawing: !!fl.objectDrawingMode };
    if (typeof jsfl === "string") req.jsfl = jsfl;
    if (typeof symbol === "string") req.symbol = symbol;
    if (oneStep) { req.step = oneStep; req.stepNumber = oneSteps; }
    var was = listening && !firing && doc === current ? state(doc) : null;
    var r = __edit(doc.__index, JSON.stringify(req));
    renaming = op === "renameItem" || op === "moveToFolder" || (op === "setItemProperty" && args[0] === "name");
    try { refresh(doc); } finally { renaming = false; }
    if (was) {
      var now = state(doc), n = LAYER_CALLS[op];
      // Entering or leaving a symbol, or another scene, tells nothing.
      if (n === undefined && was.scene === now.scene && was.symbol === now.symbol) {
        if (was.layer !== now.layer) n = 1;
        else if (was.frame !== now.frame) fire("frameChanged");
      }
      while (n-- > 0) fireLayer();
    }
    return JSON.parse(r);
  }

  function state(doc) { return JSON.parse(__state(doc.__index)); }

  // Behaviors (panels.rs): a script edit, its result, an error thrown.
  function behaviorCall(op, req) {
    var r = JSON.parse(__behavior(op, JSON.stringify(req)));
    if (r && r.error) throw new Error(r.error);
    return r;
  }
  // Whose behaviors: one selected button or movie clip instance, else the current frame
  // (ActionScript 2.0 documents only, as the panel).
  function behaviorOwner(doc) {
    if (doc.asVersion > 2) throw new Error("Behaviors need an ActionScript 2.0 document");
    var sel = doc.selection;
    if (sel.length === 1 && sel[0].elementType === "instance" && sel[0].instanceType === "symbol"
        && (sel[0].symbolType === "button" || sel[0].symbolType === "movie clip")) {
      var el = sel[0];
      return { what: el.symbolType === "button" ? "button" : "movieclip",
        get: function () { return el.actionScript || ""; },
        set: function (s) { el.actionScript = s; } };
    }
    if (sel.length > 0) throw new Error("Behaviors: select one button or movie clip instance, or nothing");
    var tl = doc.getTimeline();
    var f = tl.layers[tl.currentLayer].frames[tl.currentFrame];
    return { what: "frame",
      get: function () { return f.actionScript || ""; },
      set: function (s) { f.actionScript = s; } };
  }
  var editOn = edit;

  // Writing calls down as JSFL (History steps, Save As Command).
  var DOM = "fl.getDocumentDOM()";
  var TL = DOM + ".getTimeline()";
  // An element of the current timeline, by its [layer, keyframe, element] path.
  function elementRef(doc, p) {
    if (p.length > 3 && p[3] !== null) return null;
    var tl = doc.getTimeline && doc.getTimeline();
    var l = tl && tl.layers && tl.layers[p[0]];
    var k = l && l.__keyframes && l.__keyframes[p[1]];
    if (!k) return null;
    var ref = TL + ".layers[" + p[0] + "].frames[" + k.startFrame + "].elements[" + p[2] + "]";
    var inner = p[4] || [];
    // Through `members`: a raw shape inside isn't among them (no reference).
    var el = k.elements && k.elements[p[2]];
    for (var m = 0; m < inner.length; m++) {
      var it = el && el.__inner && el.__inner[inner[m]];
      var at = it && el.members ? el.members.indexOf(it) : -1;
      if (at < 0) return null;
      ref += ".members[" + at + "]";
      el = it;
    }
    return ref;
  }
  // A value as a JavaScript literal (null: it has none).
  function lit(doc, v) {
    if (v === undefined) return "undefined";
    if (v === null || typeof v === "number" || typeof v === "boolean" || typeof v === "string")
      return JSON.stringify(v);
    if (typeof v !== "object") return null;
    if (v.__path) return elementRef(doc, v.__path);
    var parts = [], x, i;
    if (Array.isArray(v)) {
      for (i = 0; i < v.length; i++) { x = lit(doc, v[i]); if (x === null) return null; parts.push(x); }
      return "[" + parts.join(", ") + "]";
    }
    for (var k in v) {
      x = lit(doc, v[k]);
      if (x === null) return null;
      parts.push((/^[A-Za-z_$][\w$]*$/.test(k) ? k : JSON.stringify(k)) + ": " + x);
    }
    return "{" + parts.join(", ") + "}";
  }
  // `target(args…);`, trailing undefined arguments left out.
  function callText(doc, target, args) {
    var n = args.length;
    while (n > 0 && args[n - 1] === undefined) n--;
    var parts = [];
    for (var i = 0; i < n; i++) {
      var x = lit(doc, args[i]);
      if (x === null) return undefined;
      parts.push(x);
    }
    return target + "(" + parts.join(", ") + ");";
  }
  // A library item as a script names it (undefined: it isn't one).
  function itemRef(doc, v) {
    var i = v ? doc.library.items.indexOf(v) : -1;
    return i < 0 ? undefined : DOM + ".library.items[" + i + "]";
  }
  function setText(doc, target, v) {
    var x = target === null ? null : lit(doc, v);
    return x === null ? undefined : target + " = " + x + ";";
  }

  // Shape geometry (geometry.rs), read when a script first asks for it: Vertex, Edge,
  // HalfEdge and Contour objects linked to each other.
  var geomDoc = null;
  // `rec(edit)`: records an edit of the shape (`shape.endEdit` applies them).
  function geometryOf(g, rec) {
    if (!g) return { vertices: [], edges: [], contours: [], __cubics: [] };
    var vs = [], es = [], hs = [], cs = [], i;
    for (i = 0; i < g.vertices.length; i++) vs.push({ x: g.vertices[i].x, y: g.vertices[i].y });
    for (i = 0; i < g.__halfEdges.length; i++) hs.push({ id: g.__halfEdges[i].id, index: g.__halfEdges[i].index });
    for (i = 0; i < g.edges.length; i++) {
      var se = g.edges[i];
      es.push({ id: se.id, isLine: se.isLine, stroke: se.stroke, cubicSegmentIndex: se.cubicSegmentIndex });
    }
    for (i = 0; i < g.contours.length; i++) {
      var sc = g.contours[i];
      cs.push({ interior: sc.interior, orientation: sc.orientation, fill: sc.fill });
    }
    function at(list, k) { return (k === null || k === undefined) ? null : list[k]; }
    vs.forEach(function (v, k) {
      var h = g.vertices[k].__halfEdge;
      setHidden(v, "getHalfEdge", function () { return at(hs, h); });
      setHidden(v, "setLocation", function (x, y) {
        rec(["setLocation", v.x, v.y, Number(x), Number(y)]);
        v.x = Number(x); v.y = Number(y);
      });
    });
    hs.forEach(function (h, k) {
      var sh = g.__halfEdges[k];
      setHidden(h, "getEdge", function () { return at(es, sh.__edge); });
      setHidden(h, "getVertex", function () { return at(vs, sh.__vertex); });
      setHidden(h, "getNext", function () { return at(hs, sh.__next); });
      setHidden(h, "getPrev", function () { return at(hs, sh.__prev); });
      setHidden(h, "getOppositeHalfEdge", function () { return at(hs, sh.__opposite); });
    });
    es.forEach(function (e, k) {
      var se = g.edges[k];
      setHidden(e, "getControl", function (i) {
        var q = se.__p[Math.max(0, Math.min(2, i | 0))];
        return { x: q[0], y: q[1] };
      });
      setHidden(e, "getHalfEdge", function (i) { return at(hs, se.__halfEdges[i ? 1 : 0]); });
      setHidden(e, "setControl", function (i, x, y) {
        i = Math.max(0, Math.min(2, i | 0));
        rec(["setControl", se.id, i, Number(x), Number(y)]);
        se.__p[i] = [Number(x), Number(y)];
      });
      setHidden(e, "splitEdge", function (t) { rec(["splitEdge", se.id, Number(t)]); });
    });
    cs.forEach(function (c, k) {
      var h = g.contours[k].__halfEdge;
      setHidden(c, "getHalfEdge", function () { return at(hs, h); });
    });
    return { vertices: vs, edges: es, contours: cs, __cubics: g.__cubics || [] };
  }
  function lazyGeometry(el, doc) {
    var loc = el.__shape;
    delete el.__shape;
    setHidden(el, "__geom", null);
    setHidden(el, "__loc", loc);
    // A shape that isn't a group has no members ([]).
    if (!el.members) el.members = [];
    if (el.__geomLive) return;
    setHidden(el, "__geomLive", true);
    setHidden(el, "__edits", null);
    // Read again after each edit: the element's object is kept when only its outline changed.
    function geom() {
      if (!el.__geom || el.__geomAt !== doc.__refreshes) {
        setHidden(el, "__geomAt", doc.__refreshes);
        el.__geom = geometryOf(JSON.parse(__geometry(doc.__index, JSON.stringify(el.__loc))), rec);
      }
      return el.__geom;
    }
    // Edits wait for endEdit; outside a session each one applies at once.
    function apply(edits) {
      el.__geom = null;
      if (edits.length) edit(doc, "shapeEdit", [el.__loc, edits]);
    }
    function rec(x) {
      if (el.__edits) el.__edits.push(x);
      else apply([x]);
    }
    setHidden(el, "beginEdit", function () { if (!el.__edits) el.__edits = []; });
    setHidden(el, "endEdit", function () {
      var edits = el.__edits || [];
      el.__edits = null;
      apply(edits);
    });
    setHidden(el, "deleteEdge", function (i) { rec(["deleteEdge", i | 0]); });
    ["vertices", "edges", "contours"].forEach(function (k) {
      delete el[k];
      Object.defineProperty(el, k, {
        enumerable: true, configurable: true,
        get: function () { return geom()[k]; },
        // A refresh writes the snapshot's empty lists: the geometry is read again.
        set: function () { el.__geom = null; }
      });
    });
    // Cubic segments: one per edge (edge.cubicSegmentIndex), as points.
    Object.defineProperty(el, "numCubicSegments", {
      enumerable: true, configurable: true,
      get: function () { return el.edges.length; }
    });
    setHidden(el, "getCubicSegmentPoints", function (i) {
      var c = geom().__cubics[i | 0];
      if (!c) return undefined;
      return c.map(function (p) { return { x: p.x, y: p.y }; });
    });
  }

  // Element links: libraryItem by name, group members, shape geometry.
  function link(el, items) {
    if (el.__libraryItem !== undefined) {
      // A live instance's can be set (liveProto).
      if (el.__swaps) setHidden(el, "__item", items[el.__libraryItem] || null);
      else el.libraryItem = items[el.__libraryItem] || null;
      delete el.__libraryItem;
    }
    if (el.__shape !== undefined && geomDoc) lazyGeometry(el, geomDoc);
    if (el.members) for (var m = 0; m < el.members.length; m++) link(el.members[m], items);
    // A group's items in the model's order (members by their place, raw shapes as they are).
    if (el.__inner !== undefined) {
      var inner = el.__inner;
      delete el.__inner;
      for (var q = 0; q < inner.length; q++) {
        if (typeof inner[q] === "number") inner[q] = el.members[inner[q]] || null;
        else if (inner[q]) link(inner[q], items);
      }
      setHidden(el, "__inner", inner);
    }
  }

  // A group's members' paths: the group's, its owner (null on the timeline edited) and the
  // indices inside it (`[layer, keyframe, element, owner, [member, …]]`), for selections in
  // group-editing mode.
  function memberPaths(el, path, edoc) {
    var all = el.__inner;
    if (!all) return;
    var inner = path[4] || [];
    for (var m = 0; m < all.length; m++) {
      if (!all[m]) continue;
      var mp = [path[0], path[1], path[2], path[3] === undefined ? null : path[3], inner.concat([m])];
      setHidden(all[m], "__path", mp);
      if (edoc) setHidden(all[m], "__doc", edoc);
      if (edoc && !mp[3] && all[m].elementType === "text" && !all[m].setTextString) textMethods(all[m], edoc);
      memberPaths(all[m], mp, edoc);
    }
  }

  // Fills `arr` in place with `items`. (Not by `arr.length = 0`: boa 0.21 remembers where it
  // found `length` and from the second time on only writes the number, so what was past the
  // new end could still be read.)
  function refill(arr, items) {
    arr.splice(0, arr.length);
    for (var i = 0; i < items.length; i++) arr.push(items[i]);
    return arr;
  }

  // The edited timeline's layers: parentLayer can be set (it goes to the host). One
  // accessor on a shared prototype (Boa's property caches mishandle setters defined per
  // object when the same assignment runs again: tl_fold_unparent).
  var LIVE_LAYER = {};
  Object.defineProperty(LIVE_LAYER, "parentLayer", {
    enumerable: true, configurable: true,
    get: function () {
      var all = this.__doc.getTimeline().layers, q = this.__parent;
      return (q >= 0 && q < all.length) ? all[q] : null;
    },
    set: function (v) {
      var to = v && v.__index !== undefined ? v.__index : -1;
      edit(this.__doc, "setParentLayer", [this.__index, to],
        TL + ".layers[" + this.__index + "].parentLayer = " +
        (to < 0 ? "null" : TL + ".layers[" + to + "]") + ";");
    }
  });

  // Layer properties a script can assign (`layer.name = …`): setLayerProperty on that layer.
  var LAYER_PROPS = ["name", "locked", "visible", "outline", "color", "layerType", "height"];
  var LAYER_LIVE = {};
  LAYER_PROPS.forEach(function (p) {
    LAYER_LIVE[p] = true;
    Object.defineProperty(LIVE_LAYER, p, {
      enumerable: true, configurable: true,
      get: function () { return this["__" + p]; },
      set: function (v) {
        edit(this.__doc, "setLayerProperty", [p, v, this.__index],
          setText(this.__doc, TL + ".layers[" + this.__index + "]." + p, v));
      }
    });
  });

  // A component instance's parameters: setting one's value goes to the host (one shared
  // accessor, as for LIVE_LAYER).
  // A List's value is its choices (parameters named ""), listIndex the chosen one; a value
  // is text whatever its type.
  function paramRef(p) {
    var ref = elementRef(p.__doc, p.__el.__path);
    return ref ? ref + ".parameters[" + p.__index + "]" : undefined;
  }
  function choices(p) { return p.__value.map(function (c) { return c.value; }); }
  function setList(p, list, index, call) {
    var doc = p.__doc, el = p.__el, r = paramRef(p);
    index = Math.max(0, Math.min(index, list.length - 1));
    edit(doc, "setComponentList", [el.__path, p.name, list, list.length ? list[index] : ""],
      r ? r + call + ";" : undefined);
    p.__value = list.map(function (c) { return choice(c); });
    p.__listIndex = index;
  }
  function choice(v) {
    var c = {};
    ["name", "value", "valueType"].forEach(function (k) { c[k] = k == "name" ? "" : k == "value" ? String(v) : "List"; });
    setHidden(c, "toString", paramString);
    return c;
  }
  function paramString() { return "[object Parameter]"; }
  var PARAM_METHODS = {
    // Adds an item to a List's choices; listIndex keeps its number, as in legacy 5.5.
    insertItem: function (index, name, value, type) {
      if (this.valueType !== "List") return;
      var list = choices(this), i = Math.max(0, Math.min(index | 0, list.length));
      list.splice(i, 0, String(value));
      setList(this, list, this.__listIndex,
        ".insertItem(" + (index | 0) + ", " + lit(this.__doc, name) + ", " + lit(this.__doc, value) + ", " + lit(this.__doc, type) + ")");
    },
    // Takes one out (legacy 5.5's script stops here: fixed).
    removeItem: function (index) {
      if (this.valueType !== "List") return;
      var list = choices(this), i = index | 0;
      if (i < 0 || i >= list.length || list.length < 2) return;
      list.splice(i, 1);
      setList(this, list, this.__listIndex > i ? this.__listIndex - 1 : this.__listIndex,
        ".removeItem(" + i + ")");
    }
  };
  function liveParams(el, doc) {
    var out = [];
    for (var i = 0; i < el.parameters.length; i++) {
      var src = el.parameters[i], p = {};
      setHidden(p, "__value", src.valueType === "List" ? src.value.map(function (c) { return choice(c.value); }) : src.value);
      setHidden(p, "__listIndex", src.listIndex);
      setHidden(p, "__index", i);
      setHidden(p, "__doc", doc);
      setHidden(p, "__el", el);
      p.name = src.name;
      Object.defineProperty(p, "value", {
        enumerable: true, configurable: true,
        get: function () { return this.__value; },
        set: function (v) {
          var doc = this.__doc, el = this.__el, r = paramRef(this);
          v = String(v);
          edit(doc, "setComponentParam", [el.__path, this.name, v],
            r ? r + ".value = " + lit(doc, v) + ";" : undefined);
          if (this.valueType === "List") {
            var k = choices(this).indexOf(v);
            if (k >= 0) this.__listIndex = k;
          } else this.__value = v;
        }
      });
      p.valueType = src.valueType;
      Object.defineProperty(p, "listIndex", {
        enumerable: true, configurable: true,
        get: function () { return this.__listIndex; },
        set: function (n) {
          if (this.valueType !== "List") return;
          var list = choices(this);
          n = n | 0;
          if (n < 0 || n >= list.length) return;
          setList(this, list, n, ".listIndex = " + n);
        }
      });
      p.category = src.category;
      p.verbose = src.verbose;
      setHidden(p, "toString", paramString);
      setHidden(p, "insertItem", PARAM_METHODS.insertItem);
      setHidden(p, "removeItem", PARAM_METHODS.removeItem);
      out.push(p);
    }
    el.parameters = out;
  }

  var TIMELINE_METHODS = ["insertFrames", "insertKeyframe", "insertBlankKeyframe", "removeFrames",
    "clearKeyframes", "clearFrames", "convertToKeyframes", "convertToBlankKeyframes",
    "reverseFrames", "createMotionTween", "setFrameProperty", "copyFrames", "cutFrames",
    "pasteFrames", "setSelectedFrames", "addNewLayer", "deleteLayer", "duplicateLayers",
    "reorderLayer", "setLayerProperty", "setSelectedLayers", "createMotionObject",
    "removeMotionObject", "copyMotion", "pasteMotion", "copyLayers", "cutLayers",
    "pasteLayers", "selectAllFrames", "addMotionGuide", "expandFolder",
    // SplashCraft extensions.
    "splitMotion", "joinMotion", "reverseKeyframes", "reverseMotionPath",
    "convertToFrameByFrame", "insertPropertyKeyframe", "clearPropertyKeyframe",
    "getViewKeyframes", "setViewKeyframes", "copyMotionProperties", "pasteMotionProperties",
    "synchronizeSymbols", "getShapeHints", "addShapeHint", "setShapeHint", "removeShapeHint",
    "removeAllShapeHints",
    // IK (A2).
    "getArmature", "setArmatureProperties", "setBoneProperties", "insertPose", "clearPose",
    "copyPose", "cutPose", "pastePose", "removeArmature", "poseBone", "getShapeBindings",
    "bindShape"];

  // A timeline: layers whose `frames` has an entry per frame (the keyframe covering it).
  // `tl` is the object to bring up to date; `doc` is given for the document's editable
  // timeline (its current layer and frame and its methods are live). `owner` (a library
  // symbol's name, with `odoc` its document) makes another symbol's elements' properties
  // live: they write to that symbol's timeline (`library.items[i].timeline`).
  // A layer, keyframe or element given as 0 is as it was (sent.rs): its object stays.
  function timeline(t, items, tl, doc, owner, odoc) {
    var oldLayers = tl.__layers || [], heldLayers = tl.layers || [];
    // (The lists a script may have sorted or cut are put back.)
    function keep(kf) { if (doc) kf.elements = refill(kf.elements, kf.__elements); }
    var layers = [];
    for (var i = 0; i < t.layers.length; i++) {
      var s = t.layers[i];
      if (s === 0) {
        if (doc) oldLayers[i].__keyframes.forEach(keep);
        layers.push(oldLayers[i]);
        continue;
      }
      var layer = copyInto(oldLayers[i] || (doc ? Object.create(LIVE_LAYER) : {}), s,
        { keyframes: true, parent: true }, doc ? LAYER_LIVE : null);
      var oldKeys = layer.__keyframes || [];
      var keys = [];
      var frames = [];
      for (var f = 0; f < s.keyframes.length; f++) {
        var ks = s.keyframes[f];
        if (ks === 0) {
          keep(oldKeys[f]);
          keys.push(oldKeys[f]);
          for (var m = oldKeys[f].startFrame; m < oldKeys[f].startFrame + oldKeys[f].duration; m++) frames[m] = oldKeys[f];
          continue;
        }
        // The element objects a script may hold, taken before copyInto clears the
        // keyframe's own properties (its elements list among them), so they stay current.
        var oldEls = (oldKeys[f] && oldKeys[f].__elements) || [];
        var held = (oldKeys[f] && oldKeys[f].elements) || [];
        var kf = copyInto(oldKeys[f] || {}, ks, { elements: true },
          doc || (owner && odoc) ? FRAME_LIVE : null);
        var els = [];
        for (var e = 0; e < ks.elements.length; e++) {
          var src = ks.elements[e];
          if (src === 0) { els.push(oldEls[e]); continue; }
          // Video instances have their own properties.
          var key = src.elementType !== "instance" ? src.elementType
            : (src.instanceType === "video" || src.instanceType === "embedded video") ? "video" : "instance";
          var edoc = doc || (owner ? odoc : null);
          var props = edoc ? (LIVE_PROPS[key] || null) : null;
          // The same object while the element keeps its type (its accessors are its type's).
          var prev = oldEls[e] && oldEls[e].elementType === src.elementType
            && oldEls[e].instanceType === src.instanceType ? oldEls[e] : null;
          var el = copyInto(prev || (edoc ? Object.create(liveProto(key, props)) : {}), src, null, props);
          // A symbol instance without filters lists `filters`, undefined (legacy 5.5).
          if (key === "instance" && src.instanceType === "symbol" && !("filters" in src)) el.filters = undefined;
          setHidden(el, "__path", owner && !doc ? [i, f, e, owner] : [i, f, e]);
          if (edoc) setHidden(el, "__doc", edoc);
          link(el, items);
          memberPaths(el, el.__path, edoc);
          if (doc && el.parameters) liveParams(el, doc);
          if (doc && el.elementType === "text" && !el.setTextString) textMethods(el, doc);
          if (doc && el.instanceType === "bitmap" && !el.getBits) bitmapMethods(el, doc);
          els.push(el);
        }
        kf.elements = refill(held, els);
        setHidden(kf, "__elements", els);
        setHidden(kf, "__layer", i);
        if (doc && !kf.__live) liveFrame(kf, doc);
        else if (!doc && owner && odoc && !kf.__live) liveFrame(kf, odoc, owner);
        keys.push(kf);
        for (var n = kf.startFrame; n < kf.startFrame + kf.duration; n++) frames[n] = kf;
      }
      setHidden(layer, "__keyframes", keys);
      layer.frames = refill(layer.frames || [], frames);
      setHidden(layer, "__parent", s.parent);
      layers.push(layer);
    }
    for (var j = 0; j < layers.length; j++) {
      setHidden(layers[j], "__index", j);
      if (doc) {
        setHidden(layers[j], "__doc", doc);
      } else {
        var p = layers[j].__parent;
        layers[j].parentLayer = (p >= 0 && p < layers.length) ? layers[p] : null;
      }
    }
    // A live (current scene's) timeline's name is an accessor: assigning it renames the scene.
    if (tl.__live) setHidden(tl, "__name", t.name); else tl.name = t.name;
    setHidden(tl, "__guides", t.guides || "");
    // A scene's: null (legacy 5.5 gives undefined; the manual null). A symbol's is set by
    // refresh.
    if (tl.libraryItem === undefined) setHidden(tl, "libraryItem", null);
    if (!tl.getGuidelines) setHidden(tl, "getGuidelines", function () { return guidelinesXml(tl.__guides); });
    tl.frameCount = t.frameCount;
    tl.layers = refill(heldLayers, layers);
    setHidden(tl, "__layers", layers);
    tl.layerCount = layers.length;
    if (doc && !tl.__live) liveTimeline(tl, doc);
    if (!doc && tl.currentFrame === undefined) { tl.currentFrame = 0; tl.currentLayer = 0; }
    return tl;
  }

  // Frame properties kept hidden (their accessors go to the host).
  var FRAME_LIVE = { actionScript: true, soundName: true, soundSync: true, soundEffect: true,
    soundLoop: true, soundLoopMode: true };
  // Frame properties a script can assign (`frame.name = …`): setFrameProperty on that
  // keyframe.
  var FRAME_PROPS = ["name", "labelType", "tweenType", "tweenEasing", "motionTweenRotate",
    "motionTweenRotateTimes", "motionTweenScale", "motionTweenSync", "motionTweenSnap",
    "motionTweenOrientToPath", "shapeTweenBlend"];
  FRAME_PROPS.forEach(function (p) { FRAME_LIVE[p] = true; });
  // Custom ease switches (frameSetCustomEaseFlag on that keyframe).
  var FRAME_EASE_FLAGS = ["hasCustomEase", "useSingleEaseCurve"];
  FRAME_EASE_FLAGS.forEach(function (p) { FRAME_LIVE[p] = true; });
  // Frame methods (motion tweens, custom eases): [host op, returns a value].
  var FRAME_METHODS = {
    isMotionObject: ["frameIsMotionObject", true],
    is3DMotionObject: ["frameIs3DMotionObject", true],
    hasMotionPath: ["frameHasMotionPath", true],
    getMotionObjectXML: ["frameGetMotionObjectXML", true],
    getCustomEase: ["frameGetCustomEase", true],
    setMotionObjectXML: ["frameSetMotionObjectXML", false],
    setMotionObjectDuration: ["frameSetMotionObjectDuration", false],
    selectMotionPath: ["frameSelectMotionPath", false],
    convertMotionObjectTo3D: ["frameConvertMotionObjectTo3D", false],
    convertMotionObjectTo2D: ["frameConvertMotionObjectTo2D", false],
    setCustomEase: ["frameSetCustomEase", false]
  };
  var FRAME_SOUND = ["soundName", "soundSync", "soundEffect", "soundLoop", "soundLoopMode"];

  function liveFrame(kf, doc, owner) {
    setHidden(kf, "__live", true);
    // Another symbol's frame (`library.items[i].timeline`): its edits go to that symbol,
    // without JSFL text for History.
    var target = function (p) {
      return owner ? null : TL + ".layers[" + kf.__layer + "].frames[" + kf.startFrame + "]." + p;
    };
    var edit = function (d, op, args, jsfl) { return editOn(d, op, args, jsfl, owner); };
    for (var i = 0; i < FRAME_SOUND.length; i++) {
      (function (p) {
        Object.defineProperty(kf, p, {
          enumerable: true, configurable: true,
          get: function () { return kf["__" + p]; },
          set: function (v) {
            edit(doc, "setFrameSound", [kf.startFrame, kf.__layer, p, v], setText(doc, target(p), v));
          }
        });
      })(FRAME_SOUND[i]);
    }
    // A motion tween's target instance name ("" for other frames). Legacy 5.5 reads "" and
    // aborts on a set; here the set names the instance (the manual).
    Object.defineProperty(kf, "tweenInstanceName", {
      enumerable: true, configurable: true,
      get: function () {
        return kf.tweenType === "motion object" && kf.elements[0] ? String(kf.elements[0].name || "") : "";
      },
      set: function (v) {
        if (kf.tweenType === "motion object" && kf.elements[0]) kf.elements[0].name = String(v);
      }
    });
    FRAME_PROPS.forEach(function (p) {
      Object.defineProperty(kf, p, {
        enumerable: true, configurable: true,
        get: function () { return kf["__" + p]; },
        set: function (v) {
          edit(doc, "setFrameProperty", [p, v, kf.startFrame, kf.startFrame + 1, kf.__layer],
            setText(doc, target(p), v));
        }
      });
    });
    FRAME_EASE_FLAGS.forEach(function (p) {
      Object.defineProperty(kf, p, {
        enumerable: true, configurable: true,
        get: function () { return kf["__" + p]; },
        set: function (v) {
          edit(doc, "frameSetCustomEaseFlag", [kf.__layer, kf.startFrame, p, !!v],
            setText(doc, target(p), !!v));
        }
      });
    });
    Object.keys(FRAME_METHODS).forEach(function (name) {
      var m = FRAME_METHODS[name];
      Object.defineProperty(kf, name, {
        enumerable: false, configurable: true, writable: true,
        value: function () {
          var args = [kf.__layer, kf.startFrame];
          for (var i = 0; i < arguments.length; i++) args.push(arguments[i]);
          var r = edit(doc, m[0], args, m[1] ? undefined : (owner ? undefined : callText(doc, target(name), arguments)));
          return m[1] ? r : undefined;
        }
      });
    });
    Object.defineProperty(kf, "soundLibraryItem", {
      enumerable: true, configurable: true,
      get: function () {
        var by = doc.library.__byName || {};
        return kf.__soundName ? (by[kf.__soundName] || null) : null;
      },
      set: function (v) {
        edit(doc, "setFrameSound", [kf.startFrame, kf.__layer, "soundName", v ? v.name : ""],
          target("soundLibraryItem") && (v ? itemRef(doc, v) : true)
            ? target("soundLibraryItem") + " = " + (v ? itemRef(doc, v) : "null") + ";" : undefined);
      }
    });
    Object.defineProperty(kf, "actionScript", {
      enumerable: true, configurable: true,
      get: function () { return kf.__actionScript; },
      set: function (v) {
        edit(doc, "setFrameScript", [kf.startFrame, String(v), kf.__layer],
          setText(doc, TL + ".layers[" + kf.__layer + "].frames[" + kf.startFrame + "].actionScript", String(v)));
      }
    });
  }

  // Element properties a script can set (they go to the host).
  var TRANSFORM_PROPS = { rotation: true, scaleX: true, scaleY: true, skewX: true, skewY: true,
    matrix: true, transformationPoint: true, objectSpaceBounds: true };
  var DOC_ACCESS = ["accName", "description", "silent", "forceSimple", "autoLabel"];
  var ACCESS_PROPS = { accName: true, description: true, shortcut: true, tabIndex: true,
    silent: true, forceSimple: true, colorMode: true, colorRedPercent: true,
    colorGreenPercent: true, colorBluePercent: true, colorAlphaPercent: true,
    colorRedAmount: true, colorGreenAmount: true, colorBlueAmount: true,
    colorAlphaAmount: true };
  function withAccess(o) {
    for (var k in ACCESS_PROPS) o[k] = true;
    return o;
  }
  function withTransform(o) {
    for (var k in TRANSFORM_PROPS) o[k] = true;
    return o;
  }
  var LIVE_PROPS = {
    instance: withTransform(withAccess({ name: true, loop: true, firstFrame: true,
      cacheAsBitmap: true, blendMode: true, symbolType: true, visible: true,
      bitmapRenderMode: true, buttonTracking: true, width: true, height: true, x: true, y: true,
      actionScript: true, locked: true, colorMode: true, colorAlphaPercent: true,
      colorAlphaAmount: true, colorRedPercent: true, colorRedAmount: true,
      colorGreenPercent: true, colorGreenAmount: true, colorBluePercent: true,
      colorBlueAmount: true, rotationX: true, rotationY: true, rotationZ: true, z: true,
      centerPoint3DX: true, centerPoint3DY: true, centerPoint3DZ: true })),
    video: withTransform({ name: true, width: true, height: true, locked: true, x: true, y: true }),
    shape: withTransform({ width: true, height: true, x: true, y: true, locked: true }),
    text: withTransform({ name: true, locked: true, textType: true, lineType: true, renderAsHTML: true,
      selectable: true, border: true, scrollable: true, fontRenderingMode: true,
      maxCharacters: true, variableName: true, antiAliasSharpness: true,
      antiAliasThickness: true, orientation: true, autoExpand: true, useDeviceFonts: true,
      embeddedCharacters: true, embedRanges: true, embedVariantGlyphs: true,
      localizationStringID: true, accName: true, description: true, shortcut: true,
      silent: true, tabIndex: true })
  };

  // element.selected: whether the element is in the document's selection; setting it adds
  // the element to the selection or takes it out (as legacy 5.5 does).
  function samePath(a, b) {
    return a[0] === b[0] && a[1] === b[1] && a[2] === b[2] &&
      JSON.stringify(a[4] || []) === JSON.stringify(b[4] || []);
  }
  // An element's live properties and `selected`: accessors on one prototype per element
  // type, reading the element's hidden `__name` values and writing through its `__doc`.
  // Not per object: Boa's property caches skip a setter defined on each object when the same
  // assignment runs again on another one (as LIVE_LAYER notes).
  var LIVE_PROTOS = {};
  function liveProto(key, props) {
    var k0 = props ? key : "";
    if (LIVE_PROTOS[k0]) return LIVE_PROTOS[k0];
    var p = {};
    Object.defineProperty(p, "selected", {
      enumerable: true, configurable: true,
      get: function () {
        var sel = state(this.__doc).selection;
        for (var i = 0; i < sel.length; i++) if (samePath(sel[i], this.__path)) return true;
        return false;
      },
      set: function (v) {
        var doc = this.__doc, sel = state(doc).selection, paths = [], had = false;
        for (var i = 0; i < sel.length; i++) {
          if (samePath(sel[i], this.__path)) had = true;
          else paths.push(sel[i]);
        }
        if (!!v === had) return;
        if (v) paths.push(this.__path);
        var ref = elementRef(doc, this.__path);
        edit(doc, "setSelection", paths, setText(doc, ref && ref + ".selected", !!v));
      }
    });
    // A movie clip's matte colour for 24-bit bitmap caching and whether it is used
    // (symbolInstance.backgroundColor, usesBackgroundColor). Legacy 5.5 reads and sets the
    // colour (default #ffffff, a number becomes "#rrggbb") but saves neither, and lacks
    // usesBackgroundColor: both are kept for the session here, by the instance's place.
    if (props && (key === "instance" || key === "video")) {
      // element.libraryItem = item: Swap Symbol.
      setHidden(p, "__swaps", true);
      Object.defineProperty(p, "libraryItem", {
        enumerable: true, configurable: true,
        get: function () { return this.__item; },
        set: function (v) {
          var doc = this.__doc, ref = elementRef(doc, this.__path), item = itemRef(doc, v);
          edit(doc, "setElementProp", [this.__path, "libraryItem", v ? v.name : null],
            ref && item ? ref + ".libraryItem = " + item + ";" : undefined);
        }
      });
    }
    if (key === "instance") {
      var bgKey = function (el) {
        var d = el.__doc, tl = d && d.getTimeline ? d.getTimeline() : null;
        return (tl ? tl.name : "") + "|" + JSON.stringify(el.__path);
      };
      var bgStore = function (el) {
        var d = el.__doc || {};
        if (!d.__background) setHidden(d, "__background", {});
        return d.__background;
      };
      Object.defineProperty(p, "backgroundColor", {
        enumerable: true, configurable: true,
        get: function () { var b = bgStore(this)[bgKey(this)]; return b ? b.color : "#ffffff"; },
        set: function (v) {
          var c = typeof v == "number" ? "#" + ("00000" + (v & 0xffffff).toString(16)).slice(-6)
            : String(v).toLowerCase().slice(0, 7);
          var st = bgStore(this), k = bgKey(this);
          st[k] = { color: c, uses: st[k] ? st[k].uses : false };
        }
      });
      // useBackgroundColor is legacy 5.5's name; usesBackgroundColor the manual's.
      ["useBackgroundColor", "usesBackgroundColor"].forEach(function (name) {
        Object.defineProperty(p, name, {
          enumerable: name === "useBackgroundColor", configurable: true,
          get: function () { var b = bgStore(this)[bgKey(this)]; return b ? b.uses : false; },
          set: function (v) {
            var st = bgStore(this), k = bgKey(this);
            st[k] = { color: st[k] ? st[k].color : "#ffffff", uses: !!v };
          }
        });
      });
    }
    // element.getTransformationPoint(): the transformation point in the element's own
    // coordinates (transformX/transformY taken back through its matrix), to the twip.
    // element.setTransformationPoint(point): as the document's, on this element (an
    // instance's point in its own coordinates).
    Object.defineProperty(p, "setTransformationPoint", {
      enumerable: false, configurable: true, writable: true,
      value: function (pt) {
        edit(this.__doc, "setTransformationPoint", [{ x: Number(pt.x), y: Number(pt.y) }, this.__path]);
      }
    });
    // Not enumerable: legacy 5.5's for…in lists properties, not methods.
    Object.defineProperty(p, "getTransformationPoint", {
      enumerable: false, configurable: true, writable: true,
      value: function () {
        var m = this.matrix, det = m ? m.a * m.d - m.b * m.c : 0;
        if (!det) return { x: 0, y: 0 };
        var x = this.transformX - m.tx, y = this.transformY - m.ty;
        var tw = function (v) { return Math.round(v * 20) / 20; };
        return { x: tw((m.d * x - m.c * y) / det), y: tw((m.a * y - m.b * x) / det) };
      }
    });
    // Persistent data (symbol and bitmap instances keep it).
    // getPersistentData answers 0 for a name it doesn't have, as legacy 5.5.
    [["getPersistentData", "getElementData"], ["hasPersistentData", "hasElementData"],
      ["setPersistentData", "setElementData"], ["removePersistentData", "removeElementData"]]
      .forEach(function (m) {
        Object.defineProperty(p, m[0], {
          enumerable: false, configurable: true, writable: true,
          value: function () {
            var args = [this.__path];
            for (var i = 0; i < arguments.length; i++) args.push(arguments[i]);
            var r = edit(this.__doc, m[1], args);
            return m[0] === "getPersistentData" || m[0] === "hasPersistentData" ? r : undefined;
          }
        });
      });
    // element.layer: the layer it is on (listed by for…in, as legacy 5.5 lists it).
    //
    Object.defineProperty(p, "layer", {
      enumerable: true, configurable: true,
      get: function () {
        var doc = this.__doc, path = this.__path;
        if (!doc || !path) return undefined;
        var tl = path.length > 3 ? (doc.library.__byName[path[3]] || {}).timeline : doc.getTimeline();
        return tl && tl.layers[path[0]];
      }
    });
    for (var k in props || {}) {
      (function (name) {
        Object.defineProperty(p, name, {
          enumerable: true, configurable: true,
          get: function () { return this["__" + name]; },
          set: function (v) {
            var doc = this.__doc, path = this.__path, ref = elementRef(doc, path);
            edit(doc, "setElementProp", [path, name, v], setText(doc, ref && ref + "." + name, v));
          }
        });
      })(k);
    }
    // Shapes and texts aren't locked in the model: what a script sets reads so until the next
    // edit.
    if (key === "shape" || key === "text") {
      Object.defineProperty(p, "locked", {
        enumerable: true, configurable: true,
        get: function () {
          return this.__lockedAt === this.__doc.__refreshes ? this.__lockedAs : this.__locked;
        },
        set: function (v) {
          setHidden(this, "__lockedAs", v);
          setHidden(this, "__lockedAt", this.__doc.__refreshes);
        }
      });
    }
    // A script changes the matrix it read and assigns it, to this element or another: a copy at
    // each read (what it changed was dropped at the next edit, when every object was made again).
    if (props && props.matrix) {
      Object.defineProperty(p, "matrix", {
        enumerable: true, configurable: true,
        get: function () {
          var m = this.__matrix;
          return m && { a: m.a, b: m.b, c: m.c, d: m.d, tx: m.tx, ty: m.ty };
        },
        set: Object.getOwnPropertyDescriptor(p, "matrix").set
      });
    }
    // transformationPoint and objectSpaceBounds: a copy at each read, as
    // Legacy 5.5 gives; setting the point is setTransformationPoint, setting the bounds does
    // nothing.
    if (props && props.transformationPoint) {
      Object.defineProperty(p, "transformationPoint", {
        enumerable: true, configurable: true,
        get: function () { var t = this.__transformationPoint; return t && { x: t.x, y: t.y }; },
        set: function (v) { if (v) this.setTransformationPoint({ x: Number(v.x), y: Number(v.y) }); }
      });
      Object.defineProperty(p, "objectSpaceBounds", {
        enumerable: true, configurable: true,
        get: function () {
          var b = this.__objectSpaceBounds;
          return b && { left: b.left, top: b.top, right: b.right, bottom: b.bottom };
        },
        set: function () {}
      });
    }
    LIVE_PROTOS[k0] = p;
    return p;
  }

  // A bitmap instance's pixels: `bits` is a string, two bytes
  // to a character (low byte first), B G R A premultiplied per pixel; setBits replaces the
  // library bitmap's pixels (4 bytes a pixel whatever `depth` says).
  function bitmapMethods(el, doc) {
    el.getBits = function () {
      var r = edit(doc, "getBits", [el.__path]);
      var s = "";
      for (var i = 0; i < r.codes.length; i += 4096)
        s += String.fromCharCode.apply(null, r.codes.slice(i, i + 4096));
      return { height: r.height, width: r.width, depth: 32, bits: s, cTab: 0 };
    };
    el.setBits = function (bitmap) {
      var bits = String(bitmap.bits), bytes = [];
      for (var i = 0; i < bits.length; i++) {
        var c = bits.charCodeAt(i);
        bytes.push(c & 255, c >> 8);
      }
      edit(doc, "setBits", [el.__path, Number(bitmap.width), Number(bitmap.height), bytes,
        Number(bitmap.depth) || 32]);
    };
  }

  function textMethods(el, doc) {
    // The text selection (document.setTextSelection), 0 to 0 when it is elsewhere.
    ["selectionStart", "selectionEnd"].forEach(function (k) {
      Object.defineProperty(el, k, {
        enumerable: true, configurable: true,
        get: function () {
          var t = doc.__textSelOf && doc.__textSelOf(this);
          return t ? (k === "selectionStart" ? t.start : t.end) : 0;
        },
        set: function (v) {
          var t = doc.__textSelOf && doc.__textSelOf(this);
          var a = t ? t.start : 0, b = t ? t.end : 0;
          if (k === "selectionStart") a = Number(v); else b = Number(v);
          doc.selection = [this];
          doc.setTextSelection(Math.min(a, b), Math.max(a, b));
        }
      });
    });
    Object.defineProperty(el, "length", {
      enumerable: true, configurable: true,
      get: function () { return this.getTextString().length; }
    });
    el.setTextString = function () {
      var args = [el.__path];
      for (var i = 0; i < arguments.length; i++) args.push(arguments[i]);
      var ref = elementRef(doc, el.__path);
      edit(doc, "setTextString", args, ref ? callText(doc, ref + ".setTextString", arguments) : undefined);
      return true;
    };
    el.setTextAttr = function () {
      var args = [el.__path];
      for (var i = 0; i < arguments.length; i++) args.push(arguments[i]);
      var ref = elementRef(doc, el.__path);
      edit(doc, "setTextAttr", args, ref ? callText(doc, ref + ".setTextAttr", arguments) : undefined);
      return true;
    };
    el.getTextString = function (from, to) {
      var t = "";
      for (var r = 0; r < el.textRuns.length; r++) t += el.textRuns[r].characters;
      if (from === undefined) return t;
      return t.substring(from, to === undefined ? t.length : to);
    };
    // getTextAttr(name [, start [, end]]): the attribute over the whole text, the one
    // character at start, or start up to end; undefined when it differs within the range
    // (the manual). characterSpacing is the old name of letterSpacing.
    el.getTextAttr = function (name, from, to) {
      var key = String(name) === "characterSpacing" ? "letterSpacing" : String(name);
      var per = [];
      for (var r = 0; r < el.textRuns.length; r++) {
        var run = el.textRuns[r];
        for (var c = 0; c < run.characters.length; c++) per.push(run.textAttrs);
      }
      var a = from === undefined ? 0 : Number(from);
      var b = from === undefined ? per.length : (to === undefined ? a + 1 : Number(to));
      a = Math.max(0, Math.min(a, per.length));
      b = Math.max(a, Math.min(b, per.length));
      if (a === b) {
        // No characters (an empty field, or a range past the end): the attributes there.
        var at = per[Math.min(a, per.length - 1)] || (el.textRuns[0] && el.textRuns[0].textAttrs);
        return at ? at[key] : undefined;
      }
      var v = per[a][key];
      for (var i = a + 1; i < b; i++) if (per[i][key] !== v) return undefined;
      return v;
    };
  }

  // Document methods the host runs (those not done yet throw "… is not supported yet").
  var DOC_METHODS = ["setCustomFill", "setCustomStroke", "setStroke", "setStrokeColor",
    "setStrokeSize", "setStrokeStyle", "addNewRectangle", "addNewOval",
    "addNewLine", "addNewPrimitiveRectangle", "addNewPrimitiveOval", "addNewText", "mouseClick",
    "mouseDblClk", "deleteSelection", "selectAll", "group", "unGroup", "breakApart", "union", "deleteEnvelope",
    "convertSelectionToBitmap", "traceBitmap",
    "intersect", "punch", "crop", "expandFill", "softenFillEdges", "smoothSelection",
    "straightenSelection", "advancedSmoothSelection", "advancedStraightenSelection", "optimizeCurves", "arrange", "setRectangleObjectProperty",
    "setOvalObjectProperty", "scaleSelection", "rotateSelection", "convertToSymbol",
    "swapElement", "align", "distribute", "match", "space", "setTransformationPoint",
    "resetTransformation", "distributeToLayers", "convertLinesToFills", "setElementProperty",
    "setElementTextAttr", "enterEditMode", "exitEditMode", "selectNone", "getCustomFill",
    "getCustomStroke", "addFilter", "removeFilter", "removeAllFilters", "changeFilterOrder",
    "disableFilter", "enableFilter", "disableAllFilters", "enableAllFilters",
    "disableOtherFilters", "setFilterProperty", "setFilters", "getFilters", "setBlendMode",
    "skewSelection", "duplicateSelection", "setInstanceAlpha", "setInstanceBrightness",
    "setInstanceTint", "addDataToDocument", "getDataFromDocument",
    "removeDataFromDocument", "documentHasData", "importFile", "addNewScene", "duplicateScene", "deleteScene", "renameScene", "reorderScene", "editScene", "applyPreset", "addComponent", "clipCopy", "clipCut", "clipPaste",
    "getSelectionRect", "setSelectionRect", "setSelectionBounds", "transformSelection",
    "unlockAllElements", "addDataToSelection", "removeDataFromSelection", "rotate3DSelection",
    "translate3DSelection", "translate3DCenter", "setTextRectangle", "getMobileSettings",
    "setMobileSettings"];

  // Library item properties a script can assign, each written by `set(item, prop, value)`.
  // The accessors work through `this` (the item's hidden `__v_` values and `__doc`): Boa's
  // property caches may run one object's accessor for another of the same shape.
  function liveItemProps(it, props, set) {
    props.forEach(function (p) {
      var v = it[p];
      setHidden(it, "__v_" + p, v);
      Object.defineProperty(it, p, {
        enumerable: v !== undefined || props === LINKAGE_PROPS, configurable: true,
        get: function () { return this["__v_" + p]; },
        set: function (x) { set(this, p, x); }
      });
    });
  }
  // A sound item's compression settings: set on the host's item (soundItem properties).
  var SOUND_PROPS = ["compressionType", "useImportedMP3Quality", "bitRate", "bits",
    "sampleRate", "quality", "convertStereoToMono"];
  function setSound(it, p, x) { edit(it.__doc, "setSoundItem", [it.__v_name, p, x]); }
  // Library item properties a script can assign: the name (renameItem), and a symbol's
  // type and linkage (setItemProperty on that item).
  var ITEM_PROPS = ["symbolType", "linkageExportForAS", "linkageExportInFirstFrame",
    "linkageIdentifier", "linkageClassName", "linkageBaseClass", "linkageExportForRS",
    "linkageImportForRS", "linkageURL", "sourceFilePath", "sourceLibraryName",
    "sourceAutoUpdate"];
  // A bitmap's Bitmap Properties: set on the host's item.
  var BITMAP_PROPS = ["allowSmoothing", "compressionType", "quality", "useImportedJPEGQuality",
    "useDeblocking"];
  function setBitmap(it, p, x) { edit(it.__doc, "setBitmapItem", [it.__v_name, p, x]); }
  // A font symbol's settings (fontItem).
  var FONT_PROPS = ["font", "size", "bold", "italic", "bitmap", "embeddedCharacters",
    "embedRanges", "embedVariantGlyphs", "isDefineFont4Symbol"];
  function setFont(it, p, x) { edit(it.__doc, "setFontItem", [it.__v_name, p, x]); }
  var SYMBOL_TYPES = { "movie clip": true, graphic: true, button: true };
  function setItem(it, p, x) {
    if (p === "name") edit(it.__doc, "renameItem", [String(x).split("/").pop(), it.__v_name]);
    else edit(it.__doc, "setItemProperty", [p, x, it.__v_name]);
  }
  function liveItem(it, doc) {
    setHidden(it, "__doc", doc);
    // Persistent data on the item (item.addData …).
    setHidden(it, "addData", function (name, type, data) { edit(doc, "setItemData", [this.__v_name, name, type, data]); });
    setHidden(it, "removeData", function (name) { edit(doc, "removeItemData", [this.__v_name, name]); });
    setHidden(it, "getData", function (name) { return edit(doc, "getItemData", [this.__v_name, name]); });
    setHidden(it, "hasData", function (name) { return edit(doc, "hasItemData", [this.__v_name, name]); });
    var props = SYMBOL_TYPES[it.itemType] ? ITEM_PROPS.concat(["name"]) : ["name"];
    liveItemProps(it, props, setItem);
    if (it.itemType === "sound") liveItemProps(it, SOUND_PROPS, setSound);
    if (it.itemType === "bitmap") liveItemProps(it, BITMAP_PROPS, setBitmap);
    if (it.itemType === "font") liveItemProps(it, FONT_PROPS, setFont);
    if (!SYMBOL_TYPES[it.itemType]) liveItemProps(it, LINKAGE_PROPS, setItem);
    if (it.itemType === "video") videoItem(it, doc);
    if (it.itemType === "bitmap" || it.itemType === "sound") fileItem(it, doc);
    // Every item lists its linkage properties, undefined when not set (bitmaps, sounds and
    // symbols).
    LINKAGE_PROPS.forEach(function (p) {
      if (!(p in it)) Object.defineProperty(it, p, { enumerable: true, configurable: true, writable: true, value: undefined });
    });
    if (it.itemType === "movie clip" || it.itemType === "button") {
      // Export SWC File… and Convert to Compiled Clip.
      setHidden(it, "exportSWF", function (uri) {
        return __exportSymbolSWF(doc.__index, this.__v_name, String(uri));
      });
      setHidden(it, "exportSWC", function (uri) {
        return __exportSWC(doc.__index, this.__v_name, String(uri));
      });
      setHidden(it, "convertToCompiledClip", function () {
        edit(doc, "convertToCompiledClip", [this.__v_name]);
      });
    }
  }
  var LINKAGE_PROPS = ["linkageExportForAS", "linkageExportForRS", "linkageImportForRS",
    "linkageExportInFirstFrame", "linkageIdentifier", "linkageClassName", "linkageBaseClass",
    "linkageURL"];
  // bitmapItem and soundItem: whether the imported file is still there and unchanged since
  // its import, and exportToFile (a bitmap as PNG or JPEG, a sound as WAV).
  //
  function fileItem(it, doc) {
    function exists(o) { return !!o.sourceFilePath && FLfile.exists(o.sourceFilePath); }
    Object.defineProperty(it, "sourceFileExists", {
      enumerable: true, configurable: true,
      get: function () { return exists(this); }
    });
    Object.defineProperty(it, "sourceFileIsCurrent", {
      enumerable: true, configurable: true,
      get: function () {
        // Not changed since it was imported.
        return exists(this) && parseInt(FLfile.getModificationDate(this.sourceFilePath), 16) <=
          parseInt(this.fileLastModifiedDate, 16);
      }
    });
    setHidden(it, "exportToFile", function (uri, quality) {
      return __exportItem(doc.__index, this.__v_name, String(uri), quality === undefined ? 80 : Number(quality));
    });
  }
  // videoItem: whether the imported file is still there, and unchanged since its import;
  // exportToFLV.
  function videoItem(it, doc) {
    // Its linkage properties are there, all undefined.
    ["linkageBaseClass", "linkageClassName", "linkageExportForAS", "linkageExportForRS",
      "linkageExportInFirstFrame", "linkageIdentifier", "linkageImportForRS", "linkageURL"]
      .forEach(function (p) {
        Object.defineProperty(it, p, { enumerable: true, configurable: true, writable: true, value: undefined });
      });
    function exists(o) { return o.sourceFilePath !== "" && FLfile.exists(o.sourceFilePath); }
    Object.defineProperty(it, "sourceFileExists", {
      enumerable: true, configurable: true,
      get: function () { return exists(this); }
    });
    Object.defineProperty(it, "sourceFileIsCurrent", {
      enumerable: true, configurable: true,
      get: function () {
        return exists(this) && FLfile.getModificationDate(this.sourceFilePath) === this.fileLastModifiedDate;
      }
    });
    setHidden(it, "exportToFLV", function (uri) {
      return __exportFLV(doc.__index, this.__v_name, String(uri));
    });
  }

  var LIBRARY_METHODS = ["selectItem", "addNewItem", "duplicateItem", "renameItem", "deleteItem",
    "newFolder", "moveToFolder", "setItemProperty", "addItemToDocument", "editItem"];

  // timeline.getGuidelines' XML, as legacy 5.5 gives it (a line each).
  function guidelinesXml(attr) {
    var s = "<guidelines>\n", re = /<guideline direction="(h|v)">([^<]*)<\/guideline>/g, m;
    while ((m = re.exec(attr || "")) !== null)
      s += '<guideline direction="' + m[1] + '">' + m[2].replace(/^\s+|\s+$/g, "") + "</guideline>\n";
    return s + "</guidelines>\n";
  }

  function liveTimeline(tl, doc) {
    setHidden(tl, "__live", true);
    tl.setGuidelines = function (xml) {
      return edit(doc, "setGuidelines", [String(xml)], callText(doc, TL + ".setGuidelines", [xml])) === true;
    };
    // Edit ▸ Timeline ▸ Copy Motion as ActionScript 3.0 (missing in legacy 5.5).
    tl.copyMotionAsAS3 = function () {
      var code = edit(doc, "motionAsAS3", []);
      if (typeof code == "string") fl.clipCopyString(code);
    };
    // Shows a mask's masking while authoring: the mask layer (`layer`, or the current one,
    // or a layer it masks) and the layers it masks are locked.
    tl.showLayerMasking = function (layer) {
      var i = layer === undefined ? tl.currentLayer : Number(layer), l = tl.layers[i];
      if (!l || (l.layerType !== "mask" && l.layerType !== "masked")) {
        fl.trace("showLayerMasking: layer " + i + " is not a mask or masked layer.");
        return;
      }
      var mask = l.layerType === "mask" ? l : l.parentLayer;
      if (!mask) return;
      for (var k = 0; k < tl.layers.length; k++) {
        var x = tl.layers[k];
        if ((x === mask || x.layerType === "masked" && x.parentLayer === mask) && !x.locked) x.locked = true;
      }
    };
    // Control ▸ Play / stop on the stage (once the script has run).
    tl.startPlayback = function () { __appRequest(JSON.stringify({ playback: true })); };
    tl.stopPlayback = function () { __appRequest(JSON.stringify({ playback: false })); };
    // Queries: layers by name, the selected layers and frames, a property of the selected
    // frames or layers (undefined when they differ).
    tl.findLayerIndex = function (name) {
      var r = [];
      for (var i = 0; i < tl.layers.length; i++) if (tl.layers[i].name === name) r.push(i);
      return r.length ? r : undefined;
    };
    tl.getSelectedFrames = function () { return state(doc).frameSelection.slice(); };
    tl.getSelectedLayers = function () {
      var st = state(doc), fs = st.frameSelection, seen = {}, r = [];
      for (var i = 0; i < fs.length; i += 3) if (!seen[fs[i]]) { seen[fs[i]] = true; r.push(fs[i]); }
      if (!r.length) r.push(st.layer);
      return r.sort(function (a, b) { return a - b; });
    };
    tl.getFrameProperty = function (prop, start, end) {
      var st = state(doc), layer = tl.layers[st.layer];
      if (!layer) return undefined;
      var a = st.frame, b = st.frame + 1;
      if (start !== undefined) {
        a = Number(start); b = end === undefined ? a + 1 : Number(end);
      } else {
        var fs = st.frameSelection;
        for (var k = 0; k < fs.length; k += 3) if (fs[k] === st.layer) { a = fs[k + 1]; b = fs[k + 2]; break; }
      }
      var v, first = true;
      for (var f = a; f < b; f++) {
        var fr = layer.frames[f];
        if (!fr) continue;
        if (first) { v = fr[prop]; first = false; } else if (fr[prop] !== v) return undefined;
      }
      return v;
    };
    tl.getLayerProperty = function (prop) {
      var ls = tl.getSelectedLayers(), v = tl.layers[ls[0]] ? tl.layers[ls[0]][prop] : undefined;
      for (var i = 1; i < ls.length; i++) if (tl.layers[ls[i]] && tl.layers[ls[i]][prop] !== v) return undefined;
      return v;
    };
    setHidden(tl, "__name", tl.name);
    Object.defineProperty(tl, "name", {
      enumerable: true, configurable: true,
      get: function () { return tl.__name; },
      set: function (v) {
        if (String(v) !== tl.__name) edit(doc, "renameScene", [String(v)], setText(doc, TL + ".name", v));
      }
    });
    Object.defineProperty(tl, "currentFrame", {
      enumerable: true, configurable: true,
      get: function () { return state(doc).frame; },
      set: function (v) { edit(doc, "setCurrentFrame", [v], setText(doc, TL + ".currentFrame", v)); }
    });
    Object.defineProperty(tl, "currentLayer", {
      enumerable: true, configurable: true,
      get: function () { return state(doc).layer; },
      set: function (v) { edit(doc, "setCurrentLayer", [v], setText(doc, TL + ".currentLayer", v)); }
    });
    for (var m = 0; m < TIMELINE_METHODS.length; m++) {
      (function (op) {
        tl[op] = function () { return edit(doc, op, arguments, callText(doc, TL + "." + op, arguments)); };
      })(TIMELINE_METHODS[m]);
    }
  }

  // A symbol item's timeline is read from the host when a script first asks for it; then
  // each refresh keeps it up to date (`__tl`).
  function itemTimeline(it, doc, held) {
    setHidden(it, "__tl", held || null);
    Object.defineProperty(it, "timeline", {
      enumerable: true, configurable: true,
      get: function () {
        if (!this.__tl) {
          var t = JSON.parse(__symbolTimeline(doc.__index, doc.__key, this.__v_name));
          if (!t) return undefined;
          geomDoc = doc;
          this.__tl = timeline(t, doc.library.__byName, {}, null, this.__v_name, doc);
          setHidden(this.__tl, "libraryItem", this);
        }
        return this.__tl;
      }
    });
  }

  // Brings a document's objects up to date with the host's document: the host gives what
  // differs since the last time (sent.rs), so what is kept here must be what it thinks.
  function refresh(doc) {
    try { update(doc, JSON.parse(__snapshot(doc.__index, doc.__key))); }
    catch (e) { __forget(doc.__key); throw e; }
  }
  function update(doc, snap) {
    geomDoc = doc;
    setHidden(doc, "__refreshes", (doc.__refreshes || 0) + 1);
    var access = {};
    for (var k in snap.document) {
      if (k === "currentTimeline") continue;
      if (DOC_ACCESS.indexOf(k) >= 0 || DOC_SETTINGS.indexOf(k) >= 0 || PUBLISH_ACCESS.indexOf(k) >= 0) access[k] = snap.document[k];
      else doc[k] = snap.document[k];
    }
    setHidden(doc, "__access", access);
    var byName = {};
    var items = [];
    // Item objects a script holds stay current: reused by name, emptied and filled again.
    var oldItems = (doc.library && doc.library.__byName) || {};
    // An item renamed or moved is the same object under its new name: the one gone for the
    // one new. A folder takes what is in it along.
    if (renaming) {
      var names = {}, made = [], gone = [];
      snap.items.forEach(function (x) {
        x = typeof x === "string" ? x : x.name;
        names[x] = true;
        if (!oldItems[x]) made.push(x);
      });
      for (var o in oldItems) if (!names[o]) gone.push(o);
      if (made.length && made.length === gone.length) {
        var shorter = function (a, b) { return b.length < a.length ? b : a; };
        var from = gone.reduce(shorter), to = made.reduce(shorter);
        var moved = gone.map(function (n) { return to + n.slice(from.length); });
        var all = gone.every(function (n, i) {
          return (n === from || n.indexOf(from + "/") === 0) && made.indexOf(moved[i]) >= 0;
        });
        if (all) gone.forEach(function (n, i) { oldItems[moved[i]] = oldItems[n]; });
      }
    }
    for (var i = 0; i < snap.items.length; i++) {
      var si = snap.items[i], name = typeof si === "string" ? si : si.name;
      var it = oldItems[name] || {};
      if (si.item) {
        var held = it.__tl;
        Object.getOwnPropertyNames(it).forEach(function (k) { delete it[k]; });
        for (var p in si.item) {
          if (p === "timeline") itemTimeline(it, doc, held); else it[p] = si.item[p];
        }
        liveItem(it, doc);
      }
      items.push(it);
      byName[name] = it;
    }
    var sym = state(doc).symbol;
    setHidden(doc, "__symbolTimeline", null);
    for (var j = 0; j < snap.items.length; j++) {
      var t = snap.items[j].timeline, live = sym !== null && items[j].name === sym;
      if (live && !t && items[j].__tl) t = unchanged(items[j].__tl);
      if (t === 1) items[j].__tl = null;
      else if (t) {
        // A timeline a script holds stays current too, while the symbol goes on being edited
        // or not.
        var was = items[j].__tl;
        if (!was || !!was.__live !== live) was = {};
        items[j].__tl = timeline(t, byName, was, live ? doc : null, items[j].name, doc);
        setHidden(items[j].__tl, "libraryItem", items[j]);
      }
      if (live) setHidden(doc, "__symbolTimeline", items[j].__tl);
    }
    var tls = doc.__timelines || [];
    var cur = state(doc).scene;
    // Timeline objects are kept by position; after a scene edit or a change of scene they
    // would be other scenes' (a live timeline's accessors on a scene now plain), so start
    // again.
    // Entering or leaving a symbol changes which timeline is live: start again too.
    if (doc.__scene !== cur || doc.__symbol !== sym || tls.length !== snap.timelines.length) tls = [];
    setHidden(doc, "__scene", cur);
    setHidden(doc, "__symbol", sym);
    var out = [];
    for (var s = 0; s < snap.timelines.length; s++) {
      out.push(snap.timelines[s] === 0 && (s !== cur || sym !== null) ? tls[s]
        : timeline(snap.timelines[s] || unchanged(tls[s]), byName, tls[s] || {}, s === cur && sym === null ? doc : null));
    }
    doc.timelines = refill(tls.length ? doc.timelines : [], out);
    setHidden(doc, "__timelines", out);
    doc.library.items = items;
    doc.library.__byName = byName;
  }
  // The live timeline as it was, for `timeline`: its lists are put back.
  function unchanged(tl) {
    return { name: tl.name, frameCount: tl.frameCount, guides: tl.__guides,
      layers: tl.__layers.map(function () { return 0; }) };
  }

  // document.width, height, frameRate, backgroundColor: setting one is Modify ▸ Document.
  var DOC_SETTINGS = ["width", "height", "frameRate", "backgroundColor", "viewAngle3D",
    "vanishingPoint3D", "rulerUnits", "autoSave", "autoSaveMinutes"];
  // Publish Settings members the snapshot gives and the document's accessors read.
  var PUBLISH_ACCESS = ["asVersion", "currentPublishProfile", "publishProfiles", "docClass",
    "as3StrictMode", "as3WarningsMode", "as3AutoDeclare", "as3ExportFrame", "as3Dialect",
    "sourcePath", "libraryPath", "externalLibraryPath"];
  // Those a script can assign (each a Publish Settings change).
  var PUBLISH_PROPS = ["docClass", "as3StrictMode", "as3WarningsMode", "as3AutoDeclare",
    "as3ExportFrame", "as3Dialect", "sourcePath", "libraryPath", "externalLibraryPath"];
  var PUBLISH_PROFILE_METHODS = ["addNewPublishProfile", "duplicatePublishProfile",
    "deletePublishProfile", "renamePublishProfile", "importPublishProfileString"];

  var docKeys = 0;
  function wrap(index) {
    var doc = {};
    setHidden(doc, "__index", index);
    setHidden(doc, "__key", ++docKeys);
    DOC_SETTINGS.forEach(function (name) {
      Object.defineProperty(doc, name, {
        enumerable: true, configurable: true,
        get: function () { return doc.__access ? doc.__access[name] : undefined; },
        set: function (v) { edit(doc, "setDocumentProp", [name, v], setText(doc, DOM + "." + name, v)); }
      });
    });
    // Accessibility (document.accName, silent, forceSimple, autoLabel, description).
    DOC_ACCESS.forEach(function (name) {
      Object.defineProperty(doc, name, {
        enumerable: true, configurable: true,
        get: function () { return doc.__access ? doc.__access[name] : undefined; },
        set: function (v) { edit(doc, "setDocumentProp", [name, v], setText(doc, DOM + "." + name, v)); }
      });
    });
    Object.defineProperty(doc, "currentTimeline", {
      enumerable: true, configurable: true,
      get: function () { return state(doc).scene; },
      set: function (v) { doc.editScene(v); }
    });
    doc.library = {
      findItemIndex: function (name) {
        var r = [];
        for (var n = 0; n < doc.library.items.length; n++) if (doc.library.items[n].name === name) r.push(n);
        return r.join(",");
      },
      itemExists: function (name) { return doc.library.__byName[name] !== undefined; },
      selectNone: function () { edit(doc, "selectNoneItems", [], DOM + ".library.selectNone();"); },
      getSelectedItems: function () {
        var names = state(doc).librarySelection, r = [];
        for (var i = 0; i < names.length; i++) {
          var it = doc.library.__byName[names[i]];
          if (it) r.push(it);
        }
        return r;
      },
      selectAll: function (select) {
        if (select === false) { doc.library.selectNone(); return; }
        var items = doc.library.items;
        for (var i = 0; i < items.length; i++) doc.library.selectItem(items[i].name, i === 0, true);
      },
      getItemType: function (name) {
        var it = name ? doc.library.__byName[name] : doc.library.getSelectedItems()[0];
        return it ? it.itemType : undefined;
      },
      getItemProperty: function (prop) {
        var it = doc.library.getSelectedItems()[0];
        return it ? it[prop] : undefined;
      },
      // A bitmap or sound read again from its source file (true when it was).
      updateItem: function (name) {
        return edit(doc, "updateItem", name === undefined ? [] : [String(name)]);
      }
    };
    for (var lm = 0; lm < LIBRARY_METHODS.length; lm++) {
      (function (op) {
        doc.library[op] = function () {
          return edit(doc, op, arguments, callText(doc, DOM + ".library." + op, arguments));
        };
      })(LIBRARY_METHODS[lm]);
    }
    // The Library's Cut, Copy and Paste between documents (SplashCraft extensions, A18): the
    // items named (default: those selected), pasted into another document's library.
    doc.library.expandFolder = function (expand, recurse, path) {
      var args = [!!expand, !!recurse];
      if (path !== undefined) args.push(String(path));
      return edit(doc, "expandLibraryFolder", args,
        callText(doc, DOM + ".library.expandFolder", arguments)) === true;
    };
    // A compiled clip from SWF bytes (an array of numbers or a string of byte codes), its
    // root movie clip exported as `linkageName`.
    doc.library.importEmbeddedSWF = function (linkageName, swfData, libName) {
      var bytes = [];
      if (typeof swfData == "string") for (var i = 0; i < swfData.length; i++) bytes.push(swfData.charCodeAt(i) & 255);
      else for (var j = 0; j < swfData.length; j++) bytes.push(Number(swfData[j]) & 255);
      edit(doc, "importEmbeddedSWF", [String(linkageName), bytes,
        libName === undefined ? String(linkageName) : String(libName)]);
    };
    doc.library.copyItems = function (names) { return edit(doc, "copyLibraryItems", [names]); };
    doc.library.cutItems = function (names) { return edit(doc, "cutLibraryItems", [names]); };
    doc.library.pasteItems = function () { return edit(doc, "pasteLibraryItems", []); };
    // The timeline edited: a symbol's (library.editItem, enterEditMode), else the scene's.
    doc.getTimeline = function () { return doc.__symbolTimeline || doc.timelines[doc.currentTimeline]; };
    // Publish Settings: the Player and ActionScript version, the profiles.
    doc.getPlayerVersion = function () { return edit(doc, "getPlayerVersion", []); };
    doc.getMetadata = function () { return edit(doc, "getMetadata", []); };
    doc.setMetadata = function (x) { return edit(doc, "setMetadata", [String(x)]); };
    doc.setPlayerVersion = function (v) {
      return edit(doc, "setPlayerVersion", [String(v)], callText(doc, DOM + ".setPlayerVersion", arguments));
    };
    PUBLISH_PROFILE_METHODS.forEach(function (op) {
      doc[op] = function () { return edit(doc, op, arguments, callText(doc, DOM + "." + op, arguments)); };
    });
    doc.importPublishProfile = function (uri) {
      var text = __read(String(uri));
      return text === undefined || text === null ? -1 : doc.importPublishProfileString(text);
    };
    Object.defineProperty(doc, "asVersion", {
      enumerable: true, configurable: true,
      get: function () { return doc.__access ? doc.__access.asVersion : undefined; },
      set: function (v) { edit(doc, "setAsVersion", [Number(v)], setText(doc, DOM + ".asVersion", v)); }
    });
    Object.defineProperty(doc, "currentPublishProfile", {
      enumerable: true, configurable: true,
      get: function () { return doc.__access ? doc.__access.currentPublishProfile : undefined; },
      set: function (v) { edit(doc, "setCurrentPublishProfile", [String(v)], setText(doc, DOM + ".currentPublishProfile", v)); }
    });
    PUBLISH_PROPS.forEach(function (name) {
      Object.defineProperty(doc, name, {
        enumerable: true, configurable: true,
        get: function () { return doc.__access ? doc.__access[name] : undefined; },
        set: function (v) { edit(doc, "setPublishProp", [name, v], setText(doc, DOM + "." + name, v)); }
      });
    });
    Object.defineProperty(doc, "publishProfiles", {
      enumerable: true, configurable: true,
      get: function () { return doc.__access ? doc.__access.publishProfiles.slice() : []; }
    });
    Object.defineProperty(doc, "selection", {
      enumerable: true, configurable: true,
      get: function () {
        var sel = state(doc).selection, out = [];
        var tl = doc.getTimeline();
        for (var i = 0; i < sel.length; i++) {
          var l = tl.layers[sel[i][0]];
          var k = l && l.__keyframes[sel[i][1]];
          var el = k && k.elements[sel[i][2]];
          // Inside a group being edited: its members.
          var inner = sel[i][4] || [];
          for (var m = 0; el && m < inner.length; m++) el = el.__inner && el.__inner[inner[m]];
          if (el) out.push(el);
        }
        return out;
      },
      set: function (els) {
        var paths = [];
        var refs = [];
        for (var i = 0; i < els.length; i++) {
          if (els[i] && els[i].__path) {
            paths.push(els[i].__path);
            refs.push(elementRef(doc, els[i].__path));
          }
        }
        var ok = refs.every(function (r) { return r !== null; });
        edit(doc, "setSelection", paths, ok ? DOM + ".selection = [" + refs.join(", ") + "];" : undefined);
      }
    });
    for (var dm = 0; dm < DOC_METHODS.length; dm++) {
      (function (op) {
        doc[op] = function () {
          var text = callText(doc, DOM + "." + op, arguments);
          // Drawing depends on Object Drawing mode.
          if (text && /^addNew/.test(op)) text = "fl.objectDrawingMode = " + !!fl.objectDrawingMode + "; " + text;
          var args = arguments, f = args[0];
          // The toolbar's matrix, unchanged, isn't one for the selection (setCustomFill).
          if (op === "setCustomFill" && f && f.__toolbarMatrix && JSON.stringify(f.matrix) === f.__toolbarMatrix) {
            var g = { matrixKept: true };
            for (var k in f) g[k] = f[k];
            args = [g];
          }
          var r = edit(doc, op, args, text);
          if (op === "getCustomFill" && r && f === "toolbar") setHidden(r, "__toolbarMatrix", JSON.stringify(r.matrix));
          // The new symbol's item.
          if (op === "convertToSymbol") {
            var its = doc.library.items;
            for (var n = 0; n < its.length; n++) if (its[n].name === r) return its[n];
            return null;
          }
          // Methods that return nothing answer undefined, as in legacy 5.5.
          return r === null ? undefined : r;
        };
      })(DOC_METHODS[dm]);
    }
    doc.moveSelectionBy = function (d) {
      var by = { x: Number(d.x), y: Number(d.y) };
      edit(doc, "moveSelectionBy", [by], callText(doc, DOM + ".moveSelectionBy", [by]));
    };
    doc.xmlPanel = function (uri) { return xmlPanel(uri, false); };
    // The selected text field (the first one selected) and its text selection
    // (setTextSelection).
    function selectedText() {
      var sel = doc.selection;
      for (var i = 0; i < sel.length; i++) if (sel[i].elementType === "text") return sel[i];
      return null;
    }
    function textSelection(el) {
      var t = doc.__textSel;
      return t && el && samePath(t.path, el.__path) ? t : null;
    }
    setHidden(doc, "__textSelOf", function (el) { return textSelection(el); });
    doc.getTextString = function (from, to) {
      var el = selectedText();
      return el ? el.getTextString(from, to) : undefined;
    };
    doc.getElementTextAttr = function (name, from, to) {
      var el = selectedText();
      return el ? el.getTextAttr(name, from, to) : undefined;
    };
    doc.setTextSelection = function (from, to) {
      var el = selectedText();
      if (!el) return false;
      var n = el.getTextString().length;
      var a = Math.max(0, Math.min(Number(from) || 0, n));
      var b = Math.max(a, Math.min(to === undefined ? a : Number(to), n));
      setHidden(doc, "__textSel", { path: el.__path, start: a, end: b });
      return true;
    };
    // setTextString(text [, start [, end]]): without a range, in place of the text
    // selection (all the text when there is none); start alone inserts there.
    doc.setTextString = function (text, from, to) {
      var el = selectedText();
      if (!el) return false;
      var t = textSelection(el), s = String(text);
      if (from === undefined && t) {
        el.setTextString(s, t.start, t.end);
        setHidden(doc, "__textSel", { path: el.__path, start: t.start + s.length, end: t.start + s.length });
      } else if (from === undefined) el.setTextString(s);
      else if (to === undefined) el.setTextString(s, Number(from), Number(from));
      else el.setTextString(s, Number(from), Number(to));
      return true;
    };
    // getElementProperty(name): the value the selected elements share; null when they
    // differ (as the manual says; legacy 5.5 answers undefined), undefined when it isn't
    // one of their properties.
    doc.getElementProperty = function (name) {
      var sel = doc.selection;
      if (!sel.length) return null;
      var key = String(name), first;
      for (var i = 0; i < sel.length; i++) {
        if (!(key in sel[i])) return undefined;
        var v = sel[i][key];
        if (i === 0) first = v;
        else if (JSON.stringify(v) !== JSON.stringify(first)) return null;
      }
      return first;
    };
    doc.getBlendMode = function () {
      var sel = doc.selection;
      for (var i = 0; i < sel.length; i++) if (sel[i].blendMode !== undefined) return sel[i].blendMode;
      return "normal";
    };
    // One element: its own point; several: their bounds' centre; none: 0, 0.
    doc.getTransformationPoint = function () {
      var sel = doc.selection;
      if (sel.length === 1) return sel[0].getTransformationPoint();
      var r = doc.getSelectionRect();
      if (!r) return { x: 0, y: 0 };
      var tw = function (v) { return Math.round(v * 20) / 20; };
      return { x: tw((r.left + r.right) / 2), y: tw((r.top + r.bottom) / 2) };
    };
    doc.canRevert = function () { return __canRevert(index); };
    doc.canTestMovie = function () { return true; };
    doc.canTestScene = function () { return true; };
    // Whether Edit Symbols has anything to edit: a symbol in the library.
    doc.canEditSymbol = function () {
      var items = doc.library.items;
      for (var i = 0; i < items.length; i++) if (SYMBOL_TYPES[items[i].itemType]) return true;
      return false;
    };
    doc.getAlignToDocument = function () { return toolOption("alignToStage"); };
    doc.setAlignToDocument = function (v) { toolOption("alignToStage", !!v); };
    Object.defineProperty(doc, "zoomFactor", {
      enumerable: true, configurable: true,
      get: function () { return toolOption("zoomFactor"); },
      set: function (v) { toolOption("zoomFactor", Number(v)); }
    });
    // Component live preview: SplashCraft always draws it; the setting is kept for scripts.
    setHidden(doc, "__livePreview", true);
    Object.defineProperty(doc, "livePreview", {
      enumerable: true, configurable: true,
      get: function () { return doc.__livePreview; },
      set: function (v) { setHidden(doc, "__livePreview", !!v); }
    });
    // Screens (slide and form documents) are gone: no document has them.
    doc.allowScreens = function () { return false; };
    Object.defineProperty(doc, "screenOutline", {
      enumerable: true, configurable: true, get: function () { return undefined; }
    });
    doc.setStageViewAngle = function (a) { doc.viewAngle3D = Number(a); };
    doc.setStageVanishingPoint = function (p) { doc.vanishingPoint3D = { x: Number(p.x), y: Number(p.y) }; };
    // Modify ▸ Combine Objects ▸ Delete Envelope: whether there was one (legacy 5.5 returns
    // nothing, and ends the script when there is none).
    // Points selected with the Subselection tool: a script can't select any, so there is
    // nothing to move (as in legacy 5.5).
    doc.moveSelectedBezierPointsBy = function () {};
    // Back to the tool's defaults: square corners, joined radii; a full, closed oval.
    doc.resetRectangleObject = function () {
      ["topLeftRadius", "topRightRadius", "bottomLeftRadius", "bottomRightRadius"].forEach(function (k) {
        doc.setRectangleObjectProperty(k, 0);
      });
      doc.setRectangleObjectProperty("lockFlag", true);
    };
    doc.resetOvalObject = function () {
      doc.setOvalObjectProperty("startAngle", 0);
      doc.setOvalObjectProperty("endAngle", 0);
      doc.setOvalObjectProperty("innerRadius", 0);
      doc.setOvalObjectProperty("closePath", true);
    };
    // An item of this or another document's library, centred on the point (bitmaps and
    // video by their top left, as library.addItemToDocument).
    doc.addItem = function (pt, item) {
      if (!item || !item.name) return false;
      var from = item.__doc;
      if (from && from !== doc) {
        if (!from.library.copyItems([item.name]) || !doc.library.pasteItems()) return false;
        // Another library's folder brings what is in it; there is nothing to place.
        if (item.itemType === "folder") { doc.selectNone(); return true; }
      }
      return doc.library.addItemToDocument({ x: Number(pt.x), y: Number(pt.y) }, item.name) !== false;
    };
    doc.importSWF = function (uri) { doc.importFile(uri, false); };
    // SplashCraft's File > Import > Import WebAssembly: the module's class in a SWC beside the
    // document (beside the module when it isn't saved), added to the library path.
    doc.importWASM = function (uri, className, swcURI) {
      if (doc.asVersion < 3) throw new Error("importWASM: the document needs ActionScript 3.0");
      var folder = doc.pathURI ? String(doc.pathURI).replace(/\/[^\/]*$/, "") : "";
      var made = JSON.parse(__convertWASM(String(uri), swcURI ? String(swcURI) : "",
        className ? String(className) : "", folder));
      edit(doc, "setPublishProp", ["addLibraryPath", made.libraryPath]);
      return made;
    };
    // Cue points from a cue point XML file (the Cue Points section's Import format,
    // <FLVCoreCuePoints><CuePoint><Time> ms, <Type>, <Name>, <Parameters>):
    // [{name, time (seconds), type, parameters: {name: value}}]. Legacy 5.5 lacks it.
    doc.loadCuepointXML = function (uri) {
      var text = __read(String(uri));
      if (text === undefined || text === null) return undefined;
      text = String(text);
      function tag(src, name) {
        var m = new RegExp("<" + name + ">([\\s\\S]*?)</" + name + ">").exec(src);
        return m ? m[1].replace(/^\s+|\s+$/g, "")
          .replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"')
          .replace(/&apos;/g, "'").replace(/&amp;/g, "&") : "";
      }
      var out = [], re = /<CuePoint>([\s\S]*?)<\/CuePoint>/g, m;
      while ((m = re.exec(text)) !== null) {
        var c = m[1], params = {}, pre = /<Parameter>([\s\S]*?)<\/Parameter>/g, p;
        while ((p = pre.exec(c)) !== null) params[tag(p[1], "Name")] = tag(p[1], "Value");
        out.push({ name: tag(c, "Name"), time: Number(tag(c, "Time")) / 1000,
          type: tag(c, "Type"), parameters: params });
      }
      return out;
    };
    // Debug ▸ Debug Movie: SplashCraft tests the movie (it has no ActionScript debugger).
    // Control ▸ Test Scene: the current scene alone.
    doc.testScene = function () { __testMovie(index, true); };
    doc.debugMovie = function () { doc.testMovie(); };
    // The selection's (and the Tools panel's) fill and stroke, through getCustomFill /
    // setCustomFill and getCustomStroke / setCustomStroke.
    doc.setFillColor = function (c) {
      // Solid, whatever the fill was; a selection's alone, the toolbar's when there is none
      // .
      var none = c === null || c === undefined;
      doc.setCustomFill(none ? { style: "noFill", selectionOnly: true }
        : { style: "solid", color: c, selectionOnly: true });
    };
    // setStroke, setStrokeColor, setStrokeSize and setStrokeStyle change only the selection's
    // stroke, not the toolbar's: the host does them.
    doc.swapStrokeAndFill = function () {
      var f = doc.getCustomFill(), k = doc.getCustomStroke();
      var fc = f.color;
      f.color = k.color;
      if (!f.style || f.style === "noFill") f.style = "solid";
      k.color = fc;
      oneStep = "swapStrokeAndFill"; oneSteps++;
      try {
        doc.setCustomFill(f);
        doc.setCustomStroke(k);
      } finally {
        oneStep = null;
      }
    };
    Object.defineProperty(doc, "viewMatrix", {
      enumerable: true, configurable: true,
      get: function () { return toolsCall("viewMatrix"); }
    });
    // Saving, reverting, publishing and exporting (publishing.rs). Without a file,
    // save() can't ask for one in a script: it returns false.
    doc.save = function () { return saveDoc(doc, ""); };
    doc.saveAndCompact = function () { return saveDoc(doc, ""); };
    // The file it was opened from or saved to (undefined before it has one).
    Object.defineProperty(doc, "pathURI", {
      enumerable: true, configurable: true,
      get: function () { return __docURI(index); }
    });
    Object.defineProperty(doc, "path", {
      enumerable: true, configurable: true,
      get: function () { var u = __docURI(index); return u === undefined ? undefined : FLfile.uriToPlatformPath(u); }
    });
    doc.revert = function () {
      var ok = __revert(index);
      if (ok) refresh(doc);
      return ok;
    };
    doc.publish = function () { return __publish(index); };
    doc.exportPublishProfileString = function (name) {
      return __profile(index, name === undefined ? "" : String(name));
    };
    // The file has a BOM and an XML declaration before the profile (byte-identical to legacy
    // 5.5's Export profile…).
    doc.exportPublishProfile = function (uri, name) {
      var text = doc.exportPublishProfileString(name);
      return text === undefined ? false : __write(String(uri), "\uFEFF<?xml version=\"1.0\"?>\n" + text, "");
    };
    // Without a file, the Export Movie dialog; cancelled,
    // false (legacy 5.5 gives true).
    function exportTo(uri, ext) {
      if (uri !== undefined && uri !== null && String(uri) !== "") return String(uri);
      return __browse("movie", doc.name.replace(/\.(fla|xfl)$/i, "") + "." + ext);
    }
    doc.exportSWF = function (uri) {
      var to = exportTo(uri, "swf");
      return to === null ? false : __exportSWF(index, to);
    };
    // Control ▸ Test Movie: the Output panel cleared, the SWF published and played.
    doc.testMovie = function () { __testMovie(index); };
    // bCurrentFrame false (the default): every frame, name0001.png, name0002.png, …
    // The Behaviors panel (SplashCraft extensions, jsfl-gaps A9): the behaviors of the
    // selected button or movie clip instance, or with nothing selected the current frame's.
    // The Bone tool (SplashCraft extensions, jsfl-gaps A2): between two instances (their
    // registration points unless points are given), or in a shape.
    doc.addBone = function (head, tail, from, to) {
      edit(doc, "addBone", [head && head.__path, tail && tail.__path, from, to]);
    };
    doc.addShapeBone = function (shape, from, to, joint) {
      edit(doc, "addShapeBone", [shape && shape.__path, from, to, joint]);
    };
    // The Deco tool and Spray Brush (SplashCraft extensions, jsfl-gaps A11).
    doc.getDecoSettings = function () { return edit(doc, "getDecoSettings", []); };
    doc.setDecoSettings = function (o) { edit(doc, "setDecoSettings", [o]); };
    doc.decoPaint = function (points, settings) { return edit(doc, "decoPaint", [points, settings]); };
    doc.sprayPaint = function (points, settings) { return edit(doc, "sprayPaint", [points, settings]); };
    // Find and Replace, grid/guides/snapping settings (SplashCraft extensions, A17/A19).
    doc.findAndReplace = function (o) { return edit(doc, "findAndReplace", [o || {}]); };
    doc.getViewSettings = function () { return edit(doc, "getViewSettings", []); };
    doc.setViewSettings = function (o) { edit(doc, "setViewSettings", [o]); };
    // The Strings panel (SplashCraft extensions, jsfl-gaps A10).
    doc.getStringsSettings = function () { return edit(doc, "getStringsSettings", []); };
    doc.setStringsSettings = function (o) { edit(doc, "setStringsSettings", [o]); };
    doc.getStrings = function () { return edit(doc, "getStrings", []); };
    doc.setString = function (id, lang, text) { edit(doc, "setString", [String(id), String(lang), String(text)]); };
    doc.removeString = function (id) { edit(doc, "removeString", [String(id)]); };
    doc.setStageLanguage = function (lang) { edit(doc, "setStageLanguage", [String(lang)]); };
    doc.getBehaviors = function () {
      return behaviorCall("list", { script: behaviorOwner(doc).get() });
    };
    doc.addBehavior = function (name, values, event) {
      var o = behaviorOwner(doc);
      o.set(behaviorCall("add", { script: o.get(), what: o.what, name: String(name),
        values: values || {}, event: event === undefined ? null : event }).script);
    };
    doc.removeBehavior = function (index) {
      var o = behaviorOwner(doc);
      o.set(behaviorCall("remove", { script: o.get(), index: Number(index) }).script);
    };
    doc.setBehaviorEvent = function (index, event) {
      var o = behaviorOwner(doc);
      o.set(behaviorCall("setEvent", { script: o.get(), index: Number(index), event: event }).script);
    };
    doc.moveBehavior = function (index, down) {
      var o = behaviorOwner(doc);
      o.set(behaviorCall("move", { script: o.get(), index: Number(index), down: down !== false }).script);
    };
    doc.editBehavior = function (index, values) {
      var o = behaviorOwner(doc);
      o.set(behaviorCall("edit", { script: o.get(), index: Number(index), values: values || {} }).script);
    };
    doc.exportPNG = function (uri, currentSettings, currentFrame) {
      var to = exportTo(uri, "png");
      return to === null ? false : __exportPNG(index, to, !!currentFrame);
    };
    doc.close = function () {
      __close(index);
      __forget(doc.__key);
      for (var d = 0; d < documents.length; d++) if (documents[d] === doc) documents.splice(d, 1);
      if (current === doc) makeCurrent(documents.length ? documents[documents.length - 1] : null);
      fire("documentClosed");
      // Nothing returned, as in legacy 5.5.
    };
    refresh(doc);
    return doc;
  }

  // The Motion Presets panel. Its presets are files under the
  // settings folder's "Motion Presets" (fl.configURI): legacy 5.5's defaults there ("Default
  // Presets/<name>" is <name>.xml), the user's in "Custom Presets" (folders as folders).
  // Without any of legacy 5.5's defaults there, SplashCraft's own built-in presets stand in as the
  // Default Presets (read with __builtinPreset).
  // As in legacy 5.5: items lists every preset however folders are open, names in order;
  // renameItem renames the selected item (its path argument is ignored); defaults can't
  // be renamed, moved or deleted.
  function SwfPanel(p) {
    Object.defineProperty(this, "name", { enumerable: true, get: function () { return p.name; }, set: function () {} });
    Object.defineProperty(this, "path", { enumerable: true, get: function () { return p.path; }, set: function () {} });
  }
  // Methods not listed by for…in (legacy 5.5's objects show only name and path).
  Object.defineProperty(SwfPanel.prototype, "call", { value: function () {
    var args = [];
    for (var i = 0; i < arguments.length; i++) args.push(arguments[i]);
    var r = __swfPanelCall(this.path, JSON.stringify(args));
    return r === undefined ? undefined : JSON.parse(r);
  } });
  Object.defineProperty(SwfPanel.prototype, "setFocus", { value: function () {
    __swfPanelFocus(this.path);
  } });

  var presetPanel = (function () {
    var DEF = "Default Presets", CUS = "Custom Presets";
    var open = {}; open[DEF] = false; open[CUS] = true;
    var selection = [];
    function base() { return fl.configURI ? fl.configURI + "Motion Presets/" : null; }
    // The file or folder of a preset path (null outside the two roots).
    function uriOf(path, folder) {
      var b = base();
      if (!b) return null;
      path = String(path);
      if (path === DEF || path === CUS) return path === CUS ? b + "Custom%20Presets" : b.replace(/\/$/, "");
      var enc = function (s) { return s.replace(/ /g, "%20"); };
      if (path.indexOf(DEF + "/") === 0) return b + enc(path.slice(DEF.length + 1)) + (folder ? "" : ".xml");
      if (path.indexOf(CUS + "/") === 0) return b + "Custom%20Presets/" + enc(path.slice(CUS.length + 1)) + (folder ? "" : ".xml");
      return null;
    }
    // The built-in default presets' names when the settings folder has none of legacy 5.5's.
    function builtins() {
      var b = base();
      if (b && (FLfile.listFolder(b.replace(/\/$/, "") + "/*.xml", "files") || []).length) return null;
      return JSON.parse(__builtinPreset(""));
    }
    // A preset's XML (undefined when it can't be read).
    function readPreset(path) {
      if (path.indexOf(DEF + "/") === 0 && builtins()) {
        var x = __builtinPreset(path.slice(DEF.length + 1));
        return x === undefined ? undefined : x;
      }
      var u = uriOf(path);
      return u ? FLfile.read(u) : undefined;
    }
    function byName(a, b) { a = a.toLowerCase(); b = b.toLowerCase(); return a < b ? -1 : a > b ? 1 : 0; }
    function list(uri, path, level, out) {
      var files = FLfile.listFolder(uri + "/*.xml", "files") || [];
      var dirs = path === DEF ? [] : (FLfile.listFolder(uri, "directories") || []);
      var names = [];
      for (var i = 0; i < files.length; i++) names.push({ n: files[i].replace(/\.xml$/i, ""), dir: false });
      for (var j = 0; j < dirs.length; j++) if (!(path === DEF && dirs[j] === CUS)) names.push({ n: dirs[j], dir: true });
      names.sort(function (a, b) { return byName(a.n, b.n); });
      for (var k = 0; k < names.length; k++) {
        var p = path + "/" + names[k].n;
        out.push(item(names[k].n, p, level, names[k].dir));
        if (names[k].dir) list(uri + "/" + names[k].n.replace(/ /g, "%20"), p, level + 1, out);
      }
    }
    function item(name, path, level, folder) {
      return { name: name, path: path, level: level, isFolder: folder,
        isDefault: path === DEF || path.indexOf(DEF + "/") === 0,
        open: folder ? !!open[path] : true };
    }
    function items() {
      var out = [], b = base(), own = builtins();
      out.push(item(DEF, DEF, 0, true));
      if (own) {
        // Listed in the panel's order (as the GUI lists them).
        for (var i = 0; i < own.length; i++) out.push(item(own[i], DEF + "/" + own[i], 1, false));
      } else if (b) list(b.replace(/\/$/, ""), DEF, 1, out);
      if (!b) return out;
      out.push(item(CUS, CUS, 0, true));
      list(b + "Custom%20Presets", CUS, 1, out);
      return out;
    }
    function find(path) {
      var all = items();
      for (var i = 0; i < all.length; i++) if (all[i].path === path) return all[i];
      return null;
    }
    function custom(path) { return String(path).indexOf(CUS + "/") === 0; }
    function parent(path) { return path.slice(0, path.lastIndexOf("/")); }
    function leaf(path) { return path.slice(path.lastIndexOf("/") + 1); }
    function target(path) { return path === undefined ? selection[0] : String(path); }
    // A folder and everything in it copied to `to` (for rename and move).
    function copyTree(from, to) {
      if (!FLfile.createFolder(to) && !FLfile.exists(to)) return false;
      var f = FLfile.listFolder(from, "files") || [], d = FLfile.listFolder(from, "directories") || [];
      for (var i = 0; i < f.length; i++) if (!FLfile.copy(from + "/" + f[i].replace(/ /g, "%20"), to + "/" + f[i].replace(/ /g, "%20"))) return false;
      for (var j = 0; j < d.length; j++) if (!copyTree(from + "/" + d[j].replace(/ /g, "%20"), to + "/" + d[j].replace(/ /g, "%20"))) return false;
      return true;
    }
    // Moves preset or folder `path` to `to` (a path), its open state with it.
    function move(path, to) {
      var it = find(path);
      if (!it || it.isDefault || !custom(to) || find(to)) return false;
      var from = uriOf(path, it.isFolder), dest = uriOf(to, it.isFolder);
      if (it.isFolder) {
        if (!copyTree(from, dest)) return false;
      } else if (!FLfile.copy(from, dest)) return false;
      FLfile.remove(from);
      var o = {};
      for (var k in open) o[k.indexOf(path) === 0 ? to + k.slice(path.length) : k] = open[k];
      open = o;
      return true;
    }
    var panel = {
      getSelectedItems: function () {
        var r = [];
        for (var i = 0; i < selection.length; i++) { var it = find(selection[i]); if (it) r.push(it); }
        return r;
      },
      // By its path, or by its name alone when one item has that name (legacy 5.5 needed
      // the whole path: jsfl-gaps B26).
      findItemIndex: function (path) {
        path = target(path);
        var all = items(), by = -1, n = 0;
        for (var i = 0; i < all.length; i++) {
          if (all[i].path === path) return i;
          if (leaf(all[i].path) === path) { by = i; n++; }
        }
        return n === 1 ? by : -1;
      },
      selectItem: function (path, replace, select) {
        path = String(path);
        if (!find(path)) return false;
        if (replace !== false) selection = [];
        var at = selection.indexOf(path);
        if (select === false) { if (at >= 0) selection.splice(at, 1); }
        else {
          if (at < 0) selection.push(path);
          // Shown: the folders holding it open.
          for (var p = parent(path); p.indexOf("/") > 0; p = parent(p)) open[p] = true;
        }
        return true;
      },
      // A folder (closed, selected); without a path "untitled folder N" in Custom Presets.
      newFolder: function (path) {
        if (path === undefined) {
          for (var n = 1; find(CUS + "/untitled folder " + n); n++) {}
          path = CUS + "/untitled folder " + n;
        }
        path = String(path);
        var p = find(parent(path));
        if (!custom(path) || find(path) || !p || !p.isFolder) return false;
        if (!FLfile.createFolder(uriOf(path, true))) return false;
        open[path] = false;
        selection = [path];
        return true;
      },
      // A preset file into Custom Presets (into the selected item's folder without a path,
      // named after the file); false when one has that name. It is selected.
      importItem: function (uri, path) {
        uri = String(uri);
        if (path === undefined) {
          var s = find(selection[0]);
          var folder = !s ? CUS : s.isFolder ? s.path : parent(s.path);
          if (!custom(folder + "/x")) folder = CUS;
          path = folder + "/" + decodeURI(uri.slice(uri.lastIndexOf("/") + 1)).replace(/\.xml$/i, "");
        }
        path = String(path);
        if (!custom(path) || find(path) || !find(parent(path))) return false;
        var xml = FLfile.read(uri);
        if (xml === undefined || !FLfile.write(uriOf(path), xml)) return false;
        for (var p = parent(path); p.indexOf("/") > 0; p = parent(p)) open[p] = true;
        open[CUS] = true;
        selection = [path];
        return true;
      },
      exportItem: function (uri, path) {
        var it = find(target(path));
        if (!it || it.isFolder) return false;
        var xml = readPreset(it.path);
        return xml !== undefined && xml !== null && FLfile.write(String(uri), xml);
      },
      // The item at `path` renamed, else the selected one (legacy 5.5 renamed the selected
      // one whatever path was given: jsfl-gaps B26).
      renameItem: function (name, path) {
        if (path !== undefined) path = find(String(path)) ? String(path) : undefined;
        if (path === undefined) path = selection[0];
        if (path === undefined) return false;
        var to = parent(path) + "/" + String(name);
        if (!move(path, to)) return false;
        selection = [to];
        return true;
      },
      moveToFolder: function (folder, path) {
        var paths = path === undefined ? selection.slice() : [String(path)];
        var f = find(String(folder));
        if (!f || !f.isFolder || !paths.length) return false;
        for (var i = 0; i < paths.length; i++) if (!move(paths[i], f.path + "/" + leaf(paths[i]))) return false;
        selection = [];
        return true;
      },
      // Opens or closes a folder (and with bRecurse the ones in it); it is selected.
      expandFolder: function (expand, recurse, path) {
        path = target(path);
        var it = find(path);
        if (!it || !it.isFolder) return false;
        var all = items(), v = expand !== false;
        for (var i = 0; i < all.length; i++) {
          var p = all[i].path;
          if (all[i].isFolder && (p === path || recurse && p.indexOf(path + "/") === 0)) open[p] = v;
        }
        selection = [path];
        return true;
      },
      deleteItem: function (path) {
        var it = find(target(path));
        if (!it || it.isDefault) return false;
        if (!FLfile.remove(uriOf(it.path, it.isFolder))) return false;
        selection = [];
        return true;
      },
      deleteFolder: function (path) {
        var it = find(target(path));
        if (!it || !it.isFolder || it.isDefault || it.path === CUS) return false;
        if (!FLfile.remove(uriOf(it.path, true))) return false;
        selection = [];
        return true;
      },
      // The selected instance's motion tween saved as a custom preset.
      addNewItem: function (path) {
        var d = fl.getDocumentDOM();
        if (!d) return false;
        if (path === undefined) {
          for (var n = 1; find(CUS + "/Custom preset " + n); n++) {}
          path = CUS + "/Custom preset " + n;
        }
        path = String(path);
        if (!custom(path) || find(path) || !find(parent(path))) return false;
        var xml = edit(d, "presetMotion", [leaf(path)]);
        if (xml === null || !FLfile.write(uriOf(path), xml)) return false;
        selection = [path];
        return true;
      },
      // Applies a preset ("Default Presets/fly-in-left"; the selected one without a path) to
      // the selected instance.
      applyPreset: function (path) {
        var d = fl.getDocumentDOM();
        var it = find(target(path));
        if (!d || !it || it.isFolder) return false;
        var xml = readPreset(it.path);
        if (xml === undefined || xml === null) return false;
        return d.applyPreset(xml) !== false;
      }
    };
    Object.defineProperty(panel, "items", { enumerable: true, get: items });
    return panel;
  })();

  // Saves `doc` (to `uri`, or its own file for ""); saved under a name, it takes the
  // file's name, as in legacy 5.5.
  function saveDoc(doc, uri) {
    var ok = __save(doc.__index, uri);
    if (ok) refresh(doc);
    return ok;
  }

  var outputPanel = {
    trace: function (msg) { __trace(String(msg)); },
    clear: function () { __clearOutput(); },
    // As legacy 5.5 writes it: a UTF-8 BOM, lines ending in "\r".
    save: function (uri, append) {
      var text = __output().replace(/\r?\n/g, "\r");
      return __write(String(uri), append ? text : "\ufeff" + text, append ? "append" : "");
    }
  };

  // Documents the app already has open (again when it hands over new ones: Engine).
  function resync() {
    __forget();
    documents.splice(0, documents.length);
    current = null;
    for (var pre = 0; pre < __preloaded(); pre++) {
      var pd = wrap(pre);
      documents.push(pd);
      current = pd;
    }
    var cur = __currentPreloaded();
    if (cur >= 0 && cur < documents.length) current = documents[cur];
  }
  resync();

  // The Code Snippets panel's insert (legacy 5.5's Configuration/CodeSnippets/CodeSnippets.jsfl
  // addSnippetToFrame, which the panel runs; written here from its behaviour): the snippet's
  // code on the current frame of an "Actions" layer (made at
  // the top if there is none; a keyframe made there if needed), its instance_name_here
  // the selected instance's name (named movieClip_N, button_N or textField_N if it has
  // none; converted to a movie clip if it can't take one), and a snippet added again has
  // its fl_ names numbered (_2, _3, … counted in the document's data).
  function findObjects(doc, test) {
    var out = [];
    if (!doc) return out;
    var tls = doc.timelines.slice();
    var items = doc.library.items;
    for (var n = 0; n < items.length; n++) if (items[n].timeline) tls.push(items[n].timeline);
    for (var t = 0; t < tls.length; t++) {
      var tl = tls[t];
      for (var l = 0; l < tl.layers.length; l++) {
        var keys = tl.layers[l].__keyframes || [];
        for (var k = 0; k < keys.length; k++) {
          var els = keys[k].elements || [];
          for (var e = 0; e < els.length; e++) {
            if (test(els[e])) out.push({ obj: els[e], keyframe: keys[k], layer: tl.layers[l], timeline: tl, parent: null });
          }
        }
      }
    }
    return out;
  }

  function addSnippetToFrame(xml) {
    var tag = function (name) {
      var m = new RegExp("<" + name + ">([\\s\\S]*?)</" + name + ">").exec(xml);
      if (!m) return "";
      var t = m[1];
      var c = /^\s*<!\[CDATA\[([\s\S]*)\]\]>\s*$/.exec(t);
      if (c) return c[1];
      return t.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"')
        .replace(/&apos;/g, "'").replace(/&amp;/g, "&");
    };
    var code = tag("code"), title = tag("title"), needsSymbol = tag("requiresSymbol") === "true";
    var doc = api.getDocumentDOM();
    if (!doc) throw new Error("Open an FLA document before running this script.");
    var tl = doc.getTimeline();
    var name = null;
    var counted = function (prefix, el) {
      var n = doc.getDataFromDocument("snippetCounter");
      if (n == 0) n = 1;
      var nm = prefix + n;
      el.name = nm;
      doc.addDataToDocument("snippetCounter", "integer", n + 1);
      return nm;
    };
    if (needsSymbol) {
      var sel = doc.selection;
      if (sel.length === 0) throw new Error("This action requires an object to be selected on Stage.");
      var el = sel.length === 1 ? sel[0] : null;
      var usable = false, prefix = "movieClip_";
      if (el && el.elementType === "instance") {
        if (el.instanceType === "symbol" && (el.symbolType === "movie clip" || el.symbolType === "button")) usable = true;
        else if (el.instanceType === "compiled clip") usable = true;
        if (el.symbolType === "button") prefix = "button_";
      } else if (el && el.elementType === "text") {
        prefix = "textField_";
        usable = el.textType === "dynamic" || el.textType === "input";
      }
      if (!usable) {
        doc.convertToSymbol("movie clip", "", "center");
        name = counted("movieClip_", doc.selection[0]);
      } else if (!el.name) {
        name = counted(prefix, el);
      } else {
        name = el.name;
      }
    }
    // The Actions layer.
    var layers = tl.layers, at = -1;
    for (var i = 0; i < layers.length; i++) {
      if (String(layers[i].name).toLowerCase() === "actions") { at = i; break; }
    }
    if (at < 0) {
      tl.currentLayer = 0;
      tl.addNewLayer("Actions");
      at = 0;
    }
    tl.setSelectedLayers(at);
    var f = tl.currentFrame, layer = tl.layers[at];
    if (f >= layer.frameCount || layer.frames[f].startFrame !== f) {
      tl.currentLayer = at;
      tl.insertKeyframe(f);
    }
    tl.currentLayer = at;
    tl.setSelectedFrames(f, f + 1);
    doc.selectNone();
    if (needsSymbol) code = code.replace(/instance_name_here/gm, name);
    var n = doc.getDataFromDocument(title);
    if (n == 0) {
      doc.addDataToDocument(title, "integer", 2);
    } else {
      code = code.replace(/(fl_(\w)*)/gm, "$1_" + n);
      doc.addDataToDocument(title, "integer", n + 1);
    }
    var frame = doc.getTimeline().layers[at].frames[f];
    frame.actionScript = frame.actionScript + code;
  }

  var api = {
    version: "SPLASHCRAFT 0,1,0,0",
    // Runs a script file (and then one of its functions). Legacy 5.5's Code Snippets script is
    // built in.
    runScript: function (uri, fn) {
      var args = [];
      for (var i = 2; i < arguments.length; i++) args.push(arguments[i]);
      if (/CodeSnippets\/CodeSnippets\.jsfl$/i.test(String(uri)) && fn === "addSnippetToFrame") {
        return addSnippetToFrame(unescape(String(args[0])));
      }
      var src = __read(String(uri));
      if (src === null || src === undefined) throw new Error("Could not read " + uri);
      (0, eval)(src);
      if (fn) return (0, eval)(fn).apply(null, args);
    },
    get swfPanels() {
      return JSON.parse(__swfPanels()).map(function (p) { return new SwfPanel(p); });
    },
    get configURI() {
      var u = __configURI();
      return u === undefined ? "" : u;
    },
    // The Motion Presets panel: applyPreset("Default Presets/fly-in-left") on the selected
    // instance (legacy 5.5's own presets are in the configuration's Motion Presets folder; the
    // user's under Custom Presets).
    // The Components panel: addItemToDocument({x, y}, "User Interface", "Button") places a
    // component from the configuration's Components documents.
    componentsPanel: {
      // The panel reads the Components folder each time it is shown: nothing to refresh.
      reload: function () { return true; },
      addItemToDocument: function (pos, group, name) {
        var base = fl.configURI;
        var d = fl.getDocumentDOM();
        if (!base || !d) return false;
        d.addComponent(base + "Components/" + group + ".fla", String(name),
          pos ? Number(pos.x) : 0, pos ? Number(pos.y) : 0);
        return true;
      }
    },
    presetPanel: presetPanel,
    // File ▸ Save as Template… (a SplashCraft extension, jsfl-gaps A22): the settings
    // folder's Templates/<category>/<name>.fla, its description set; false without a name and
    // category.
    saveAsTemplate: function (doc, name, category, description) {
      doc = doc || current;
      if (!doc) return false;
      return __saveTemplate(doc.__index, String(name), String(category),
        description === undefined ? "" : String(description));
    },
    // Chooses a tool by its JSFL name (legacy 5.5's, and SplashCraft's for the rest).
    selectTool: function (name) { toolOption("tool", String(name)); },
    // The Behaviors panel's definitions (a SplashCraft extension, jsfl-gaps A9).
    getBehaviorDefinitions: function () { return behaviorCall("definitions", {}); },
    // Window SWF panels (swf_panel.rs): a new object each time, name and path read-only.
    getSwfPanel: function (name, localized) {
      var key = localized === false ? "file" : "name";
      var list = JSON.parse(__swfPanels());
      for (var i = 0; i < list.length; i++)
        if (list[i][key] === String(name)) return new SwfPanel(list[i]);
      return null;
    },
    documents: documents,
    outputPanel: outputPanel,
    trace: function (msg) { __trace(String(msg)); },
    openDocument: function (uri) {
      var i = __open(String(uri));
      if (i < 0) throw new Error("Could not open " + uri);
      var doc = wrap(i);
      documents.push(doc);
      makeCurrent(doc);
      fire("documentOpened");
      return doc;
    },
    // As in legacy 5.5: a script's new document fires
    // documentChanged, not documentNew (that is File ▸ New's).
    // Screen documents are gone from legacy 5.5 too: a line in the Output panel, nothing made.
    createDocument: function (type) {
      type = type === undefined ? "timeline" : String(type);
      if (type === "presentation" || type === "application") {
        fl.trace("The 'createDocument(\"" + type + "\")' JS API has been deprecated.");
        return undefined;
      }
      if (type !== "timeline") throw new Error("createDocument: Argument number 1 is invalid.");
      var doc = wrap(__create());
      fireLayer();
      documents.push(doc);
      makeCurrent(doc);
      return doc;
    },
    saveDocument: function (doc, uri) {
      doc = doc || current;
      if (!doc) return false;
      return saveDoc(doc, String(uri));
    },
    closeDocument: function (doc) {
      // A document that isn't there must not close the one in front.
      if (arguments.length && !doc) throw new Error("closeDocument: Argument number 1 is invalid.");
      doc = doc || current;
      if (!doc) return false;
      doc.close();
      return true;
    },
    // Each document saved to its file (untitled ones can't ask for one in a script).
    saveAll: function () {
      for (var i = 0; i < documents.length; i++) documents[i].save();
    },
    closeAll: function () {
      while (documents.length) documents[0].close();
      return true;
    },
    revertDocument: function (doc) {
      doc = doc || current;
      return doc ? doc.revert() : false;
    },
    // Save As needs its dialog: not from a script.
    // File ▸ Save As: the host's Save dialog (the document's name to start); false when
    // cancelled.
    saveDocumentAs: function (doc) {
      doc = doc || current;
      if (!doc) return false;
      var uri = __browse("document", doc.name);
      return uri === null ? false : saveDoc(doc, uri);
    },
    // Opens the FLA, publishes it as File ▸ Publish does (with `profile` current, if it
    // has one of that name), and closes it.
    publishDocument: function (uri, profile) {
      var doc = fl.openDocument(String(uri));
      if (profile !== undefined && doc.publishProfiles.indexOf(String(profile)) >= 0) {
        doc.currentPublishProfile = String(profile);
      }
      var ok = doc.publish();
      doc.close(false);
      return ok;
    },
    compilerErrors: {
      save: function (uri, append) {
        return __write(String(uri), __compilerErrors(), append ? "append" : "");
      },
      clear: function () { __clearCompilerErrors(); }
    },
    objectDrawingMode: false,
    drawingLayer: drawingLayer,
    xmlui: xmlui,
    tools: tools,
    Math: flMath,
    xmlPanel: function (uri) { return xmlPanel(uri, false); },
    xmlPanelFromString: function (xml) { return xmlPanel(xml, true); },
    getDocumentDOM: function () { return current; },
    // The Actions panel, on the current frame's script (current layer and frame); the
    // selection is kept here, the panel's text cursor not being the script's.
    actionsPanel: (function () {
      var sel = { startIndex: 0, endIndex: 0 };
      function frame() {
        var doc = current;
        if (!doc) return null;
        var tl = doc.getTimeline(), l = tl.layers[tl.currentLayer];
        return l ? l.frames[tl.currentFrame] || null : null;
      }
      function text() { var f = frame(); return f && f.actionScript ? String(f.actionScript) : ""; }
      return {
        getText: text,
        setText: function (t) {
          var f = frame();
          if (!f) return false;
          f.actionScript = String(t);
          sel = { startIndex: 0, endIndex: 0 };
          return true;
        },
        hasSelection: function () { return sel.endIndex > sel.startIndex; },
        getSelectedText: function () { return text().substring(sel.startIndex, sel.endIndex); },
        getSelection: function () { return { startIndex: sel.startIndex, endIndex: sel.endIndex }; },
        setSelection: function (start, n) {
          var len = text().length, a = Math.max(0, Math.min(len, Number(start)));
          sel = { startIndex: a, endIndex: Math.max(a, Math.min(len, a + Number(n))) };
          return true;
        },
        replaceSelectedText: function (t) {
          var f = frame();
          if (!f) return false;
          var s0 = text();
          f.actionScript = s0.substring(0, sel.startIndex) + String(t) + s0.substring(sel.endIndex);
          var end = sel.startIndex + String(t).length;
          sel = { startIndex: end, endIndex: end };
          return true;
        },
        // The class of a variable declared (`var name:Class`) in the panel's script before
        // the selection; "" when there is none.
        getClassForObject: function (name) {
          var before = text().substring(0, sel.endIndex || text().length), m, found = "";
          var re = new RegExp("\\b(?:var|const)\\s+" + String(name).replace(/[$]/g, "\\$") +
            "\\s*:\\s*([A-Za-z_$][\\w$.]*(?:\\.<[^>]*>)?)", "g");
          while ((m = re.exec(before)) !== null) found = m[1];
          return found;
        },
        // The Actions panel's Script Assist, as the app has it.
        getScriptAssistMode: function () { return appSetting("scriptAssist") === true; },
        setScriptAssistMode: function (on) { appSetting("scriptAssist", !!on); return true; }
      };
    })(),
    get scriptURI() { return __scriptURI(); },
    findDocumentDOM: function (id) {
      for (var i = 0; i < documents.length; i++) if (documents[i].id === Number(id)) return documents[i];
      return null;
    },
    // Elements named `name` (or of type `type`) in a document's timelines, the scenes' and
    // the library's: {obj, keyframe, layer, timeline, parent}.
    findObjectInDocByName: function (name, doc) { return findObjects(doc || current, function (e) { return e.name === name; }); },
    findObjectInDocByType: function (type, doc) { return findObjects(doc || current, function (e) { return e.elementType === type; }); },
    // A file or folder the user chooses (the host's dialog): its URI, null if cancelled.
    // browseType "open", "select" (the same dialog) or "save"; the preview area (Windows
    // only in legacy 5.5) isn't shown.
    browseForFileURL: function (browseType, title) {
      return __browse(String(browseType) === "save" ? "save" : "open", title);
    },
    browseForFolderURL: function (description) { return __browse("folder", description); },
    // File ▸ Quit, once the script has ended; with false, changes are given up unasked.
    quit: function (prompt) { __appRequest(JSON.stringify({ quit: prompt === undefined || !!prompt })); },
    // Event listeners. They live as long as the script's engine
    // (an extensible tool's or panel's while it is open). An unknown type is an error, as in
    // Legacy 5.5. removeEventListener(type, id) removes that listener; with no id (the
    // manual's form, which legacy 5.5 refuses), every listener of the type this script added.
    addEventListener: function (type, fn) {
      type = String(type);
      if (EVENTS.indexOf(type) < 0 || typeof fn != "function")
        throw new Error("addEventListener: Argument number " + (EVENTS.indexOf(type) < 0 ? 1 : 2) + " is invalid.");
      var id = __listen(type);
      (listeners[type] = listeners[type] || []).push({ id: id, fn: fn });
      listening = true;
      return id;
    },
    removeEventListener: function (type, id) {
      type = String(type);
      if (id !== undefined) return __unlisten(type, Number(id));
      return (listeners[type] || []).filter(function (x) { return __unlisten(type, x.id); }).length > 0;
    },
    // Makes `doc` the current document (its window in front).
    setActiveWindow: function (doc) {
      if (doc && documents.indexOf(doc) >= 0) makeCurrent(doc);
    },
    // The places in fl.documents of the documents named `name`.
    findDocumentIndex: function (name) {
      var r = [];
      for (var i = 0; i < documents.length; i++) if (documents[i].name === String(name)) r.push(i);
      return r;
    },
    // Selects `element` in its document (its frame current), and with `editMode` edits its
    // symbol in place. In the manual; missing from legacy 5.5.
    selectElement: function (element, editMode) {
      var doc = current;
      if (!doc || !element) return false;
      try {
        var tl = doc.getTimeline(), layer = element.layer;
        if (layer) {
          var li = tl.layers.indexOf(layer);
          if (li >= 0) tl.currentLayer = li;
        }
        doc.selectNone();
        doc.selection = [element];
        if (doc.selection.length != 1) return false;
        if (editMode) doc.enterEditMode("inPlace");
        return true;
      } catch (e) { return false; }
    },
    fileExists: function (uri) { return FLfile.exists(String(uri)); },
    isFontInstalled: function (name) { return __fontInstalled(String(name)); },
    get languageCode() { return "en_US"; },
    get configDirectory() {
      var u = __configURI();
      return u ? decodeURI(String(u).replace(/^file:\/\/(localhost)?/, "")) : "";
    },
    // A URI as the player wants it: ASCII escapes decoded, others kept in lower case
    // (legacy 5.5: "file:///a%20b/c%C3%A9.swf" is "file:///a b/c%c3%a9.swf").
    // SplashCraft: a SWF's code as assembly, assembled and decompiled, and its parts as
    // files (the Scripts panel's and the SWF Contents panel's work; no legacy counterpart).
    disassembleSWF: function (uri, options) {
      return __disassembleSWF(String(uri), JSON.stringify(options || {}));
    },
    assemble: function (text, options) {
      return __assemble(String(text), JSON.stringify(options || {}),
        current ? current.__index : -1);
    },
    decompileSWF: function (uri) { return __decompileSWF(String(uri)); },
    getSWFContents: function (uri) { return JSON.parse(__swfContents(String(uri))); },
    exportSWFContents: function (uri, folderURI, options) {
      return JSON.parse(__exportSWFContents(String(uri), String(folderURI),
        JSON.stringify(options || {})));
    },
    // A WebAssembly module as an ActionScript 3.0 class in a SWC (File > Import > Import
    // WebAssembly's work without a document).
    convertWASM: function (uri, className, swcURI) {
      return JSON.parse(__convertWASM(String(uri), swcURI ? String(swcURI) : "",
        className ? String(className) : "", ""));
    },
    mapPlayerURL: function (uri) {
      return String(uri).replace(/%([0-9a-fA-F]{2})/g, function (m, h) {
        var c = parseInt(h, 16);
        return c < 0x80 ? String.fromCharCode(c) : m.toLowerCase();
      });
    },
    // File ▸ New's General list and its file types, in legacy 5.5's order (SplashCraft has no
    // device-emulator documents).
    get createNewDocList() {
      return ["ActionScript 3.0", "ActionScript 2.0", "AIR", "AIR for Android", "AIR for iOS",
        "SWF Lite 4", "ActionScript File", "ActionScript Communication File",
        "JSFL File", "Project", "ActionScript 3.0 Class", "ActionScript 3.0 Interface"];
    },
    get createNewDocListType() {
      return ["fla", "fla", "fla", "fla", "fla", "fla", "as", "asc", "jsfl", "flp", "as", "as"];
    },
    get createNewTemplateList() { return appSetting("createNewTemplateList"); },
    // File ▸ Open Recent, newest first, and each file's type (its extension).
    get mruRecentFileList() { return appSetting("mruRecentFileList"); },
    get mruRecentFileListType() {
      return appSetting("mruRecentFileList").map(function (u) {
        var m = /\.([^.\/]+)$/.exec(u);
        return m ? m[1].toLowerCase() : "";
      });
    },
    // The players a document can target (Publish Settings' list), legacy 5.5's values.
    get installedPlayers() {
      return JSON.parse(__installedPlayers());
    },
    // Megabytes in use (SplashCraft doesn't measure the app's memory: 0).
    getAppMemoryInfo: function () { return 0; },
    // Preferences: class paths (";" between entries), selection, publish cache.
    get packagePaths() { return appSetting("packagePaths"); },
    set packagePaths(v) { appSetting("packagePaths", String(v)); },
    get as3PackagePaths() { return appSetting("sourcePath"); },
    set as3PackagePaths(v) { appSetting("sourcePath", String(v)); },
    get sourcePath() { return appSetting("sourcePath"); },
    set sourcePath(v) { appSetting("sourcePath", String(v)); },
    get libraryPath() { return appSetting("libraryPath"); },
    set libraryPath(v) { appSetting("libraryPath", String(v)); },
    get externalLibraryPath() { return appSetting("externalLibraryPath"); },
    set externalLibraryPath(v) { appSetting("externalLibraryPath", String(v)); },
    get flexSDKPath() { return appSetting("flexSDKPath"); },
    set flexSDKPath(v) { appSetting("flexSDKPath", String(v)); },
    resetPackagePaths: function () { appSetting("packagePaths", ".;$(UserConfig)/Classes"); },
    resetAS3PackagePaths: function () { appSetting("sourcePath", ""); },
    get contactSensitiveSelection() { return appSetting("contactSensitiveSelection"); },
    set contactSensitiveSelection(v) { appSetting("contactSensitiveSelection", !!v); },
    get publishCacheEnabled() { return appSetting("publishCacheEnabled"); },
    set publishCacheEnabled(v) { appSetting("publishCacheEnabled", !!v); },
    get publishCacheDiskSizeMax() { return appSetting("publishCacheDiskSizeMax"); },
    set publishCacheDiskSizeMax(v) { appSetting("publishCacheDiskSizeMax", Number(v)); },
    get publishCacheMemorySizeMax() { return appSetting("publishCacheMemorySizeMax"); },
    set publishCacheMemorySizeMax(v) { appSetting("publishCacheMemorySizeMax", Number(v)); },
    get publishCacheMemoryEntrySizeLimit() { return appSetting("publishCacheMemoryEntrySizeLimit"); },
    set publishCacheMemoryEntrySizeLimit(v) { appSetting("publishCacheMemoryEntrySizeLimit", Number(v)); },
    // SplashCraft keeps no publish cache: nothing to clear.
    clearPublishCache: function () {},
    // The text onto the clipboard (once the script has run).
    clipCopyString: function (text) { __appRequest(JSON.stringify({ copy: String(text) })); },
    // Opens a script file in the script editor, or a new script of `kind` ("AS",
    // "AS3_CLASS", "AS3_INTERFACE", "ASC", "JSFL") without one.
    openScript: function (uri, kind, className) {
      __appRequest(JSON.stringify({
        script: uri ? String(uri) : null,
        kind: kind === undefined ? "AS" : String(kind),
        "class": className === undefined ? null : String(className)
      }));
    },
    // Closes the Test Movie windows: whether any was open.
    closeAllPlayerDocuments: function () {
      var was = appSetting("closePlayers");
      if (was) __appRequest(JSON.stringify({ closePlayers: true }));
      return was;
    },
    // Exports a FLA's publish profile as XML (the file opened, read and closed).
    exportPublishProfileString: function (uri, name) {
      var doc = fl.openDocument(String(uri));
      try { return doc.exportPublishProfileString(name); } finally { doc.close(false); }
    },
    // Nothing for SplashCraft to do: tools and effects are read when used, there is no idle
    // message, and breakpoints are set in the Actions panel.
    reloadTools: function () {},
    reloadEffects: function () {},
    showIdleMessage: function () {},
    toggleBreakpoint: function () {}
  };
  setHidden(api, "__resync", resync);
  // The current document's objects all made anew, to compare the kept ones with (tests).
  setHidden(api, "__anew", function () { return wrap(current.__index); });
  setHidden(api, "__fire", fire);
  return api;
})();
// The older name, which scripts still use.
var flash = fl;

// alert, confirm and prompt: XMLUI dialogs (a host without a user interface answers
// Cancel: confirm false, prompt null).
function __xmlText(v) {
  return String(v).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
}
function alert(msg) {
  fl.xmlPanelFromString('<dialog title="SplashCraft" buttons="accept"><label value="' +
    __xmlText(msg) + '"/></dialog>');
}
function confirm(msg) {
  var r = fl.xmlPanelFromString('<dialog title="SplashCraft" buttons="accept, cancel"><label value="' +
    __xmlText(msg) + '"/></dialog>');
  return !!r && r.dismiss === "accept";
}
function prompt(msg, text) {
  var r = fl.xmlPanelFromString('<dialog title="SplashCraft" buttons="accept, cancel"><label value="' +
    __xmlText(msg) + '"/><textbox id="text" value="' + __xmlText(text === undefined ? "" : text) +
    '"/></dialog>');
  return r && r.dismiss === "accept" ? String(r.text) : null;
}
