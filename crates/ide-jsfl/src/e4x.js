// E4X (ECMA-357) for JSFL: XML and XMLList, which the rewrite in e4x.rs targets. Each XML
// value is a Proxy over a list of nodes, so E4X's dynamic properties work: x.a (child
// elements), x["@a"] (attributes), x[".."+"a"] (descendants), x["*"], x[0], assignment,
// delete, `in`, `with` (filter predicates) and for-in/for-of. Namespaces are not supported;
// typeof gives "object" (or "function" for a list named like a method), not "xml".

var __e4x = (function () {
  var IS = Symbol("e4x");
  var F = Symbol("e4x filter");
  var cache = new WeakMap();

  function Node(kind, name, value) {
    this.kind = kind; // element, text, attribute, comment, processing-instruction
    this.name = name;
    this.value = value;
    this.attrs = [];
    this.children = [];
    this.parent = null;
    // Namespace declarations (xmlns, xmlns:p): written out, not attributes.
    this.ns = [];
    // The namespace URI of an element or attribute ("" for none).
    this.uri = "";
  }

  function localOf(n) {
    var c = n.name ? n.name.indexOf(":") : -1;
    return c < 0 ? n.name : n.name.slice(c + 1);
  }

  function prefixOf(name) {
    var c = name.indexOf(":");
    return c < 0 ? "" : name.slice(0, c);
  }

  function settings() {
    return {
      ignoreComments: XML.ignoreComments !== false,
      ignoreProcessingInstructions: XML.ignoreProcessingInstructions !== false,
      ignoreWhitespace: XML.ignoreWhitespace !== false,
      prettyPrinting: XML.prettyPrinting !== false,
      prettyIndent: typeof XML.prettyIndent === "number" ? XML.prettyIndent : 2
    };
  }

  // ---- Parsing ----

  // scope: namespace prefixes ("" the default) to URIs, from the enclosing elements.
  function build(j, s, parent, scope) {
    var n;
    if (j.e !== undefined) {
      n = new Node("element", j.e);
      var inner = Object.create(scope);
      for (var d = 0; d < j.a.length; d++) {
        var m = /^xmlns(?::(.*))?$/.exec(j.a[d][0]);
        if (m) { n.ns.push(j.a[d]); inner[m[1] || ""] = j.a[d][1]; }
      }
      n.uri = inner[prefixOf(j.e)] || "";
      for (var a = 0; a < j.a.length; a++) {
        if (/^xmlns(:|$)/.test(j.a[a][0])) continue;
        var at = new Node("attribute", j.a[a][0], j.a[a][1]);
        var ap = prefixOf(j.a[a][0]);
        at.uri = ap ? inner[ap] || "" : "";
        at.parent = n;
        n.attrs.push(at);
      }
      for (var c = 0; c < j.c.length; c++) {
        var ch = build(j.c[c], s, n, inner);
        if (ch) n.children.push(ch);
      }
    } else if (j.t !== undefined) {
      // Whitespace-only text goes (ignoreWhitespace); other text is kept as it is.
      var t = j.t.replace(/\uE000/g, "");
      if (s.ignoreWhitespace && /^\s*$/.test(t)) return null;
      n = new Node("text", null, t);
    } else if (j.m !== undefined) {
      if (s.ignoreComments) return null;
      n = new Node("comment", null, j.m);
    } else {
      if (s.ignoreProcessingInstructions) return null;
      var sp = j.p.search(/\s/);
      n = new Node("processing-instruction", sp < 0 ? j.p : j.p.slice(0, sp),
        sp < 0 ? "" : j.p.slice(sp).replace(/^\s+/, ""));
    }
    n.parent = parent || null;
    return n;
  }

  // Top-level nodes of XML text.
  function parseNodes(text) {
    text = String(text);
    // Legacy 5.5 refuses an XML declaration.
    if (/^\s*<\?xml[\s?]/i.test(text)) throw new SyntaxError("XML: an XML declaration is not allowed here");
    var s = settings();
    // The parser drops whitespace between tags: mark it to keep it.
    if (!s.ignoreWhitespace) text = text.replace(/>(\s+)</g, ">\uE000$1<");
    var j = JSON.parse(__xmlParse(text));
    var out = [];
    for (var i = 0; i < j.length; i++) {
      var n = build(j[i], s, null, { "": "" });
      if (n) out.push(n);
    }
    return out;
  }

  // ---- Wrapping ----

  function stateOf(v) {
    if (v === null || v === undefined) return undefined;
    var t = typeof v;
    if (t !== "object" && t !== "function") return undefined;
    return v[IS];
  }

  function isXMLValue(v) { return stateOf(v) !== undefined; }

  function wrap(n) {
    var p = cache.get(n);
    if (!p) {
      p = makeProxy({ nodes: [n], list: false, owner: null }, {});
      cache.set(n, p);
    }
    return p;
  }

  // owner: where an assignment through an empty list puts a new element: the state of
  // the value it was read from and the name ({st, name}).
  function list(nodes, owner) {
    return makeProxy({ nodes: nodes, list: true, owner: owner || null }, {});
  }

  function nodesOf(v) {
    var st = stateOf(v);
    return st ? st.nodes : null;
  }

  // ---- Queries over node lists ----

  // A property name as a matcher: "*", a plain name (no namespace), or a qualified name
  // from ns::name ("\u0000uri\u0000local", the URI "*" for any).
  function nameMatch(n, name) {
    if (name === "*") return true;
    if (name.charAt(0) === "\u0000") {
      var parts = name.split("\u0000");
      return (parts[1] === "*" || parts[1] === n.uri) && (parts[2] === "*" || parts[2] === localOf(n));
    }
    return n.uri === "" && localOf(n) === name;
  }

  // A name argument (string or QName) as a property name.
  function keyOf(v) {
    if (v && typeof v === "object" && !isXMLValue(v) && v.localName !== undefined) {
      return "\u0000" + (v.uri === null || v.uri === undefined ? "*" : v.uri) + "\u0000" + v.localName;
    }
    return String(v);
  }

  // ns::name as a property name (prefix "@" or ".." for attributes or descendants).
  function qkey(ns, local, prefix) {
    var uri = ns === "*" ? "*" : (ns && ns.uri !== undefined ? ns.uri : String(ns));
    return (prefix || "") + "\u0000" + uri + "\u0000" + local;
  }

  function childrenOf(nodes) {
    var out = [];
    for (var i = 0; i < nodes.length; i++) {
      if (nodes[i].kind === "element") out.push.apply(out, nodes[i].children);
    }
    return out;
  }

  function elementsOf(nodes, name) {
    return childrenOf(nodes).filter(function (c) { return c.kind === "element" && nameMatch(c, name); });
  }

  function attrsOf(nodes, name) {
    var out = [];
    for (var i = 0; i < nodes.length; i++) {
      var a = nodes[i].attrs;
      for (var k = 0; k < a.length; k++) if (nameMatch(a[k], name)) out.push(a[k]);
    }
    return out;
  }

  function descendantsOf(nodes, name) {
    var out = [];
    var attr = name.charAt(0) === "@";
    if (attr) name = name.slice(1);
    function walk(n) {
      for (var i = 0; i < n.children.length; i++) {
        var c = n.children[i];
        if (attr) out.push.apply(out, attrsOf([c], name));
        else if (name === "*" || (c.kind === "element" && nameMatch(c, name))) out.push(c);
        walk(c);
      }
    }
    for (var i = 0; i < nodes.length; i++) {
      if (attr) out.push.apply(out, attrsOf([nodes[i]], name));
      walk(nodes[i]);
    }
    return out;
  }

  // What property `key` of a list of nodes is.
  function select(nodes, key) {
    if (key.slice(0, 2) === "..") return descendantsOf(nodes, key.slice(2));
    if (key.charAt(0) === "@") return attrsOf(nodes, key.slice(1));
    if (key === "*") return childrenOf(nodes);
    return elementsOf(nodes, key);
  }

  function isIndex(key) { return typeof key === "string" && /^(0|[1-9]\d*)$/.test(key); }

  // ---- Strings ----

  function escText(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  function escAttr(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;")
      .replace(/\n/g, "&#xA;").replace(/\r/g, "&#xD;").replace(/\t/g, "&#x9;");
  }

  function spaces(n) { var s = ""; while (s.length < n) s += " "; return s; }

  function serialize(n, s, level) {
    var pad = s.prettyPrinting ? spaces(level * s.prettyIndent) : "";
    switch (n.kind) {
      case "text":
        return pad + escText(s.prettyPrinting ? n.value.replace(/^\s+|\s+$/g, "") : n.value);
      case "attribute":
        return pad + escAttr(n.value);
      case "comment":
        return pad + "<!--" + n.value + "-->";
      case "processing-instruction":
        return pad + "<?" + n.name + (n.value ? " " + n.value : "") + "?>";
    }
    var out = pad + "<" + n.name;
    for (var d = 0; d < n.ns.length; d++) out += " " + n.ns[d][0] + "=\"" + escAttr(n.ns[d][1]) + "\"";
    for (var a = 0; a < n.attrs.length; a++) {
      out += " " + n.attrs[a].name + "=\"" + escAttr(n.attrs[a].value) + "\"";
    }
    if (n.children.length === 0) return out + "/>";
    out += ">";
    var indent = s.prettyPrinting &&
      (n.children.length > 1 || n.children[0].kind !== "text");
    for (var c = 0; c < n.children.length; c++) {
      if (indent) out += "\n" + serialize(n.children[c], s, level + 1);
      else out += serialize(n.children[c], { prettyPrinting: false, prettyIndent: 0 }, 0);
    }
    if (indent) out += "\n" + pad;
    return out + "</" + n.name + ">";
  }

  function simple(n) {
    if (n.kind === "comment" || n.kind === "processing-instruction") return false;
    if (n.kind !== "element") return true;
    return !n.children.some(function (c) { return c.kind === "element"; });
  }

  function nodeString(n) {
    if (n.kind === "attribute" || n.kind === "text") return n.value;
    if (n.kind === "element" && simple(n)) {
      return n.children.filter(function (c) { return c.kind === "text"; })
        .map(function (c) { return c.value; }).join("");
    }
    return serialize(n, settings(), 0);
  }

  function listXMLString(nodes) {
    var s = settings();
    return nodes.map(function (n) { return serialize(n, s, 0); }).join(s.prettyPrinting ? "\n" : "");
  }

  function listString(nodes) {
    if (nodes.length === 1) return nodeString(nodes[0]);
    // ECMA-357: a list with elements in it has complex content.
    if (!nodes.some(function (n) { return n.kind === "element"; })) {
      return nodes.filter(function (n) { return n.kind !== "comment" && n.kind !== "processing-instruction"; })
        .map(nodeString).join("");
    }
    return listXMLString(nodes);
  }

  // ---- Changing trees ----

  function copyNode(n, parent) {
    var c = new Node(n.kind, n.name, n.value);
    c.parent = parent || null;
    c.ns = n.ns.slice();
    c.attrs = n.attrs.map(function (a) { return copyNode(a, c); });
    c.children = n.children.map(function (k) { return copyNode(k, c); });
    return c;
  }

  // Nodes to insert for a value: XML is copied (E4X inserts copies), anything else is text.
  function toInsert(v) {
    var ns = nodesOf(v);
    if (ns) return ns.map(function (n) { return copyNode(n, null); });
    return [new Node("text", null, v === undefined ? "undefined" : String(v))];
  }

  function adopt(nodes, parent) {
    nodes.forEach(function (n) { n.parent = parent; });
    return nodes;
  }

  function detach(n) {
    var p = n.parent;
    if (!p) return;
    var l = n.kind === "attribute" ? p.attrs : p.children;
    var i = l.indexOf(n);
    if (i >= 0) l.splice(i, 1);
    n.parent = null;
  }

  // Puts `v` where `n` is: XML replaces it; a value becomes its content (or attribute value).
  function replaceWith(n, v) {
    if (n.kind === "attribute") { n.value = String(listOrValueString(v)); return; }
    if (isXMLValue(v) || n.kind !== "element") {
      var p = n.parent;
      if (!p) return;
      var i = p.children.indexOf(n);
      var add = adopt(toInsert(v), p);
      p.children.splice.apply(p.children, [i, 1].concat(add));
      n.parent = null;
      return;
    }
    setContent(n, v);
  }

  function setContent(el, v) {
    el.children.forEach(function (c) { c.parent = null; });
    el.children = adopt(toInsert(v), el);
  }

  function listOrValueString(v) {
    var ns = nodesOf(v);
    return ns ? listString(ns) : String(v);
  }

  // A new node named by a property name (qualified: in that namespace, by local name).
  function named(kind, key, value) {
    if (key.charAt(0) !== "\u0000") return new Node(kind, key, value);
    var parts = key.split("\u0000");
    var n = new Node(kind, parts[2], value);
    n.uri = parts[1] === "*" ? "" : parts[1];
    return n;
  }

  function setAttr(el, name, v) {
    var value = listOrValueString(v);
    var at = el.attrs.filter(function (a) { return nameMatch(a, name); });
    if (at.length) {
      at[0].value = value;
      at.slice(1).forEach(detach);
    } else {
      var a = named("attribute", name, value);
      a.parent = el;
      el.attrs.push(a);
    }
  }

  function newElement(parent, name) {
    var e = named("element", name);
    e.parent = parent;
    parent.children.push(e);
    return e;
  }

  // x[key] = v on one element.
  function put(el, key, v) {
    if (el.kind !== "element") return;
    if (key.charAt(0) === "@") { setAttr(el, key.slice(1), v); return; }
    if (key === "*") { setContent(el, v); return; }
    var m = elementsOf([el], key);
    if (m.length === 0) { setContent(newElement(el, key), v); return; }
    m.slice(1).forEach(detach);
    replaceWith(m[0], v);
  }

  // The element an assignment through an empty list `st` goes to (made if need be).
  function materialize(st) {
    if (st.nodes.length) return st.nodes[0];
    var o = st.owner;
    if (!o || o.name.charAt(0) === "@" || o.name === "*" || o.name.slice(0, 2) === "..") return null;
    var parent = materialize(o.st);
    if (!parent || parent.kind !== "element") return null;
    var e = newElement(parent, o.name);
    st.nodes.push(e);
    return e;
  }

  // ---- Methods (on XML and XMLList alike; XML-only ones need a list of one) ----

  function one(st, method) {
    if (st.nodes.length !== 1) throw new TypeError("XMLList." + method + "(): the list must hold exactly one item");
    return st.nodes[0];
  }

  function qname(n) {
    if (n.kind !== "element" && n.kind !== "attribute" && n.kind !== "processing-instruction") return null;
    var local = localOf(n);
    var uri = n.uri || "";
    return {
      localName: local,
      uri: uri,
      toString: function () { return uri ? uri + "::" + local : local; }
    };
  }

  var M = {
    attribute: function (name) { return list(attrsOf(this.nodes, keyOf(name))); },
    attributes: function () { return list(attrsOf(this.nodes, "*")); },
    child: function (name) {
      if (typeof name === "number" || isIndex(String(name))) {
        var i = Number(name);
        return list(this.nodes.map(function (n) { return n.children[i]; }).filter(Boolean));
      }
      return list(select(this.nodes, keyOf(name)), { st: this, name: keyOf(name) });
    },
    children: function () { return list(childrenOf(this.nodes)); },
    comments: function () {
      return list(childrenOf(this.nodes).filter(function (c) { return c.kind === "comment"; }));
    },
    processingInstructions: function (name) {
      var nm = name === undefined ? "*" : String(name);
      return list(childrenOf(this.nodes).filter(function (c) {
        return c.kind === "processing-instruction" && nameMatch(c, nm);
      }));
    },
    copy: function () {
      var c = this.nodes.map(function (n) { return copyNode(n, null); });
      return this.list ? list(c) : wrap(c[0]);
    },
    contains: function (v) {
      var ns = nodesOf(v);
      var s = ns ? listXMLString(ns) : String(v);
      return this.nodes.some(function (n) { return (ns ? serialize(n, settings(), 0) : nodeString(n)) === s; });
    },
    descendants: function (name) { return list(descendantsOf(this.nodes, name === undefined ? "*" : keyOf(name))); },
    elements: function (name) { return list(elementsOf(this.nodes, name === undefined ? "*" : keyOf(name))); },
    hasComplexContent: function () {
      return this.nodes.length === 1 ? this.nodes[0].kind === "element" && !simple(this.nodes[0])
        : this.nodes.some(function (n) { return n.kind === "element"; });
    },
    hasSimpleContent: function () {
      return this.nodes.length === 1 ? simple(this.nodes[0])
        : !this.nodes.some(function (n) { return n.kind === "element"; });
    },
    length: function () { return this.nodes.length; },
    normalize: function () {
      function norm(n) {
        var out = [];
        n.children.forEach(function (c) {
          if (c.kind === "text") {
            var last = out[out.length - 1];
            if (last && last.kind === "text") last.value += c.value;
            else out.push(c);
          } else {
            if (c.kind === "element") norm(c);
            out.push(c);
          }
        });
        n.children = out.filter(function (c) { return c.kind !== "text" || c.value !== ""; });
      }
      this.nodes.forEach(function (n) { if (n.kind === "element") norm(n); });
      return this.self;
    },
    parent: function () {
      if (this.nodes.length === 0) return undefined;
      var p = this.nodes[0].parent;
      for (var i = 1; i < this.nodes.length; i++) if (this.nodes[i].parent !== p) return undefined;
      return p ? wrap(p) : (this.list ? undefined : null);
    },
    text: function () {
      return list(childrenOf(this.nodes).filter(function (c) { return c.kind === "text"; }));
    },
    toString: function () { return this.list ? listString(this.nodes) : nodeString(this.nodes[0]); },
    toXMLString: function () { return listXMLString(this.nodes); },
    valueOf: function () { return this.self; },
    hasOwnProperty: function (name) {
      name = String(name);
      if (isIndex(name)) return Number(name) < (this.list ? this.nodes.length : 1);
      return select(this.nodes, name).length > 0;
    },
    propertyIsEnumerable: function (name) { return isIndex(String(name)) && Number(name) < this.nodes.length; },

    // XML only.
    appendChild: function (c) {
      var n = one(this, "appendChild");
      n.children.push.apply(n.children, adopt(toInsert(c), n));
      return this.self;
    },
    prependChild: function (c) {
      var n = one(this, "prependChild");
      n.children.unshift.apply(n.children, adopt(toInsert(c), n));
      return this.self;
    },
    insertChildAfter: function (ref, c) {
      var n = one(this, "insertChildAfter");
      var at = ref === null || ref === undefined ? 0 : n.children.indexOf((nodesOf(ref) || [])[0]) + 1;
      if (ref !== null && ref !== undefined && at === 0) return undefined;
      n.children.splice.apply(n.children, [at, 0].concat(adopt(toInsert(c), n)));
      return this.self;
    },
    insertChildBefore: function (ref, c) {
      var n = one(this, "insertChildBefore");
      var at = ref === null || ref === undefined ? n.children.length : n.children.indexOf((nodesOf(ref) || [])[0]);
      if (at < 0) return undefined;
      n.children.splice.apply(n.children, [at, 0].concat(adopt(toInsert(c), n)));
      return this.self;
    },
    childIndex: function () {
      var n = one(this, "childIndex");
      return n.parent && n.kind !== "attribute" ? n.parent.children.indexOf(n) : -1;
    },
    localName: function () { var q = qname(one(this, "localName")); return q ? q.localName : null; },
    name: function () { return qname(one(this, "name")); },
    nodeKind: function () { return one(this, "nodeKind").kind; },
    replace: function (name, v) {
      var n = one(this, "replace");
      // The child goes, the value (as text, if it isn't XML) takes its place.
      function swap(c) {
        var i = n.children.indexOf(c);
        n.children.splice.apply(n.children, [i, 1].concat(adopt(toInsert(v), n)));
        c.parent = null;
      }
      if (typeof name === "number" || isIndex(String(name))) {
        var c = n.children[Number(name)];
        if (c) swap(c);
        return this.self;
      }
      var key = String(name);
      if (key === "*") { setContent(n, v); return this.self; }
      var m = elementsOf([n], key);
      if (m.length) { m.slice(1).forEach(detach); swap(m[0]); }
      return this.self;
    },
    setChildren: function (v) { setContent(one(this, "setChildren"), v); return this.self; },
    setName: function (v) { one(this, "setName").name = String(v && v.localName !== undefined && !isXMLValue(v) ? v.localName : v); },
    setLocalName: function (v) { one(this, "setLocalName").name = String(v); },
    namespace: function () { return undefined; },
    addNamespace: function () { return this.self; },
    removeNamespace: function () { return this.self; },
    setNamespace: function () {},
    inScopeNamespaces: function () { return []; },
    namespaceDeclarations: function () { return []; }
  };

  // ---- The Proxy ----

  function makeProxy(st, extra) {
    // A list named like a method is also that method (x.name() with <name> children).
    // Arrow functions have no "prototype", so the target has no fixed properties.
    var target = extra.callable ? (() => {}) : {};
    if (extra.callable) {
      delete target.name;
      delete target.length;
    }
    var proxy;
    var handler = {
      get: function (t, key) {
        if (key === IS) return st;
        if (key === Symbol.toPrimitive) {
          return function () { return st.list ? listString(st.nodes) : nodeString(st.nodes[0]); };
        }
        if (key === Symbol.iterator) {
          return function () {
            var i = 0;
            return { next: function () {
              return i < st.nodes.length ? { value: wrap(st.nodes[i++]), done: false } : { value: undefined, done: true };
            } };
          };
        }
        if (key === F) {
          return function (pred) {
            return list(st.nodes.filter(function (n) { return pred(wrap(n)); }));
          };
        }
        if (typeof key === "symbol") return undefined;
        if (key === "constructor") return st.list ? XMLList : XML;
        if (isIndex(key)) {
          var i = Number(key);
          if (!st.list) return i === 0 ? proxy : undefined;
          return i < st.nodes.length ? wrap(st.nodes[i]) : undefined;
        }
        if (Object.prototype.hasOwnProperty.call(M, key)) {
          var fn = function () { return M[key].apply(st, arguments); };
          var named = select(st.nodes, key);
          if (named.length === 0) return fn;
          return makeProxy({ nodes: named, list: true, owner: { st: st, name: key } },
            { callable: fn });
        }
        return list(select(st.nodes, key), { st: st, name: key });
      },
      set: function (t, key, v) {
        if (typeof key === "symbol") return true;
        if (st.list && isIndex(key)) {
          var i = Number(key);
          if (i < st.nodes.length) {
            replaceWith(st.nodes[i], v);
          } else {
            var e = materialize({ nodes: [], owner: st.owner });
            if (e) {
              if (isXMLValue(v)) replaceWith(e, v); else setContent(e, v);
            }
          }
          return true;
        }
        if (isIndex(key)) return true;
        var el = st.list ? (st.nodes.length <= 1 ? materialize(st) : null) : st.nodes[0];
        if (!el) {
          if (st.nodes.length > 1) throw new TypeError("can't assign to a property of an XMLList of several items");
          return true;
        }
        put(el, key, v);
        return true;
      },
      deleteProperty: function (t, key) {
        if (typeof key === "symbol") return true;
        if (isIndex(key)) {
          if (st.list) {
            var n = st.nodes[Number(key)];
            if (n) { detach(n); st.nodes.splice(Number(key), 1); }
          }
          return true;
        }
        select(st.nodes, key).forEach(detach);
        return true;
      },
      has: function (t, key) {
        if (typeof key === "symbol") return key === IS;
        if (isIndex(key)) return Number(key) < (st.list ? st.nodes.length : 1);
        return select(st.nodes, key).length > 0;
      },
      ownKeys: function () {
        var keys = [];
        for (var i = 0; i < (st.list ? st.nodes.length : 1); i++) keys.push(String(i));
        return keys.concat(Reflect.ownKeys(target).filter(function (k) {
          var d = Object.getOwnPropertyDescriptor(target, k);
          return d && !d.configurable;
        }));
      },
      getOwnPropertyDescriptor: function (t, key) {
        if (isIndex(key) && Number(key) < (st.list ? st.nodes.length : 1)) {
          return { value: handler.get(t, key), writable: true, enumerable: true, configurable: true };
        }
        return Object.getOwnPropertyDescriptor(target, key);
      },
      defineProperty: function () { return false; },
      apply: function (t, self, args) { return extra.callable.apply(self, args); }
    };
    proxy = new Proxy(target, handler);
    st.self = proxy;
    return proxy;
  }

  // ---- Constructors ----

  function toXMLNode(v) {
    if (v === undefined || v === null) return new Node("text", null, "");
    var ns = nodesOf(v);
    if (ns) {
      if (ns.length !== 1) throw new TypeError("XML(): the XMLList must hold exactly one item");
      return ns[0];
    }
    if (typeof v !== "string" && typeof v !== "object") return new Node("text", null, String(v));
    var nodes = parseNodes(String(v));
    if (nodes.length === 0) return new Node("text", null, "");
    if (nodes.length > 1) throw new SyntaxError("XML(): the markup must have one root");
    return nodes[0];
  }

  function XML(v) {
    var n = toXMLNode(v);
    // new XML(x) copies an XML value; XML(x) returns it.
    if (new.target && isXMLValue(v)) n = copyNode(n, null);
    return wrap(n);
  }
  XML.ignoreComments = true;
  XML.ignoreProcessingInstructions = true;
  XML.ignoreWhitespace = true;
  XML.prettyPrinting = true;
  XML.prettyIndent = 2;
  XML.settings = function () {
    return {
      ignoreComments: XML.ignoreComments, ignoreProcessingInstructions: XML.ignoreProcessingInstructions,
      ignoreWhitespace: XML.ignoreWhitespace, prettyPrinting: XML.prettyPrinting, prettyIndent: XML.prettyIndent
    };
  };
  XML.defaultSettings = function () {
    return { ignoreComments: true, ignoreProcessingInstructions: true, ignoreWhitespace: true,
      prettyPrinting: true, prettyIndent: 2 };
  };
  XML.setSettings = function (o) {
    var d = o || XML.defaultSettings();
    for (var k in XML.defaultSettings()) if (d[k] !== undefined) XML[k] = d[k];
  };
  Object.defineProperty(XML, Symbol.hasInstance, {
    value: function (v) { var st = stateOf(v); return !!st && !st.list; }
  });

  function XMLList(v) {
    if (v === undefined || v === null || v === "") return list([]);
    var ns = nodesOf(v);
    if (ns) return new.target ? list(ns.map(function (n) { return copyNode(n, null); })) : (stateOf(v).list ? v : list(ns));
    return list(parseNodes(String(v)));
  }
  // In legacy 5.5 an XML value is an XMLList too.
  Object.defineProperty(XMLList, Symbol.hasInstance, {
    value: function (v) { return !!stateOf(v); }
  });

  // An XML literal: text pieces around interpolated values ("c" content, "a" attribute
  // value, "n" name).
  function lit(parts, exprs, kinds) {
    var s = parts[0];
    for (var i = 0; i < exprs.length; i++) {
      var v = exprs[i];
      var k = kinds.charAt(i);
      if (k === "a") s += "\"" + escAttr(listOrValueString(v)) + "\"";
      else if (k === "n") s += String(v);
      else {
        var ns = nodesOf(v);
        if (ns) {
          var saved = XML.prettyPrinting;
          XML.prettyPrinting = false;
          try { s += listXMLString(ns); } finally { XML.prettyPrinting = saved; }
        } else {
          s += escText(String(v));
        }
      }
      s += parts[i + 1];
    }
    var t = s.replace(/^\s+/, "");
    if (t.slice(0, 2) === "<>") {
      return list(parseNodes(t.slice(2).replace(/<\/>\s*$/, "")));
    }
    return XML(s);
  }

  // for each: an XMLList's items, an object's values.
  function values(o) {
    if (o === null || o === undefined) return [];
    var st = stateOf(o);
    if (st) return st.nodes.map(wrap);
    var out = [];
    for (var k in o) out.push(o[k]);
    return out;
  }

  // Namespaces are not modelled (names match by their local part); these just hold a
  // prefix and URI.
  function Namespace(a, b) {
    var o = b === undefined ? { prefix: undefined, uri: a === undefined ? "" : String(a) }
      : { prefix: String(a), uri: String(b) };
    o.toString = function () { return o.uri; };
    return o;
  }
  function QName(a, b) {
    var ns = b === undefined ? "" : (a && a.uri !== undefined ? a.uri : String(a));
    var local = String(b === undefined ? a : b);
    return { localName: local, uri: ns, toString: function () { return ns ? ns + "::" + local : local; } };
  }

  globalThis.XML = XML;
  globalThis.Namespace = Namespace;
  globalThis.QName = QName;
  globalThis.XMLList = XMLList;
  globalThis.isXMLName = function (s) { return /^[A-Za-z_][\w.\-]*$/.test(String(s)); };
  return {
    lit: lit, values: values, F: F, defaultNamespace: "", qkey: qkey,
    // `+` (ECMA-357 §11.4.1): two XML or XMLList values make an XMLList of their nodes.
    add: function (a, b) {
      var x = nodesOf(a), y = nodesOf(b);
      return x && y ? list(x.concat(y)) : a + b;
    },
    isXML: isXMLValue,
    typeOf: function (v) { return isXMLValue(v) ? "xml" : typeof v; }
  };
})();
