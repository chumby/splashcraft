package fl.ik
{
	import flash.display.BitmapData;
	import flash.display.DisplayObject;
	import flash.display.DisplayObjectContainer;
	import flash.display.GradientType;
	import flash.display.Graphics;
	import flash.display.GraphicsPathCommand;
	import flash.display.GraphicsPathWinding;
	import flash.display.Sprite;
	import flash.geom.Matrix;
	import flash.geom.Point;
	import flash.utils.getDefinitionByName;

	/**
	 * A shape armature's outline (a `<ShapeTree>`): its contours (anchor, control, control,
	 * anchor, … about the shape's instance), each anchor's bones and weights. When the bones
	 * move, each point moves by the weighted average of its bones' moves from where they were
	 * loaded (a bone's frame: at its head joint, along it), and the outline is drawn again into the
	 * instance in place of the published shape.
	 */
	internal class IKShape
	{
		internal var instanceName:String;
		internal var instance:DisplayObject = null;
		private var _base:Matrix = null;
		private var _inverse:Matrix = null;
		/** Top-level contours: { points: [x, y, …], first: anchor number, fill, stroke, holes }. */
		private var _contours:Array = [];
		/** Each anchor's [bone number, weight, …] (bone b ends at joint b). */
		private var _anchors:Array = [];
		private var _drawn:Boolean = false;

		public function IKShape(tree:XML)
		{
			instanceName = String(tree.@instanceName);
			var next:int = 0;
			for each (var c:XML in tree.Contour)
			{
				var top:Object = contour(c, next);
				next = top.end;
				_contours.push(top);
			}
			for each (var pt:XML in tree.connections.pt)
			{
				var list:Array = [];
				for each (var l:XML in pt.line)
					list.push(int(l.@id), Number(l.@weight));
				_anchors[int(pt.@index)] = list;
			}
		}

		private function contour(c:XML, first:int):Object
		{
			var nums:Array = String(c.@data).split(",");
			var points:Array = [];
			for each (var s:String in nums)
				if (s.length)
					points.push(Number(s));
			var o:Object = { points: points, first: first, fill: c.fill[0], stroke: c.stroke[0], holes: [],
				className: String(c.@className), bitmap: null };
			var anchors:int = int((points.length / 2 + 2) / 3);
			var next:int = first + anchors;
			for each (var h:XML in c.Contour)
			{
				var hole:Object = contour(h, next);
				next = hole.end;
				o.holes.push(hole);
			}
			o.end = next;
			return o;
		}

		/** Finds the instance in `container` (now or later); true once it has it. */
		internal function bind(container:DisplayObjectContainer):Boolean
		{
			if (!instance && container)
			{
				instance = container.getChildByName(instanceName);
				if (instance)
				{
					_base = instance.transform.matrix.clone();
					_inverse = _base.clone();
					_inverse.invert();
				}
			}
			return instance != null;
		}

		/** The outline bent to `joints`' places now, drawn into the instance. */
		internal function bend(joints:Array):void
		{
			var g:Graphics = instance is Sprite ? Sprite(instance).graphics : null;
			if (!g)
				return;
			if (!_drawn)
			{
				// The published shape gives way to the drawn one (removed: hidden children
				// would still count in the instance's bounds).
				var holder:DisplayObjectContainer = instance as DisplayObjectContainer;
				while (holder && holder.numChildren)
					holder.removeChildAt(0);
				_drawn = true;
			}
			g.clear();
			// Non-zero winding: where the bent outline folds over itself it stays filled (as
			// Legacy 5.5's runtime draws it, q4fixed); holes are cut, turned against their
			// outline when they run the same way (legacy 5.5 paints a hole with its own fill,
			// #ffffff11 read as yellow: h4mover; not copied).
			for each (var c:Object in _contours)
			{
				begin(g, c);
				var cmds:Vector.<int> = new Vector.<int>();
				var data:Vector.<Number> = new Vector.<Number>();
				var outer:Array = bent(c, joints);
				path(outer, cmds, data);
				var turn:Number = area(outer);
				for each (var h:Object in c.holes)
				{
					var q:Array = bent(h, joints);
					if (area(q) * turn > 0)
						q.reverse();
					path(q, cmds, data);
				}
				g.drawPath(cmds, data, GraphicsPathWinding.NON_ZERO);
				g.endFill();
			}
		}

		/** Twice the signed area of the polygon through the anchors (every third point). */
		private static function area(q:Array):Number
		{
			var a:Number = 0;
			for (var i:int = 0; i + 3 < q.length; i += 3)
				a += q[i].x * q[i + 3].y - q[i + 3].x * q[i].y;
			return a;
		}

		/**
		 * Bone `b`'s move from where it was loaded: its frame (at its head joint, along the bone
		 * to its tail) then and now.
		 */
		private function move(joints:Array, b:int):Matrix
		{
			var tail:IKJoint = b > 0 && b < joints.length ? IKJoint(joints[b]) : null;
			var head:IKJoint = tail ? tail.parent : null;
			if (!head || !head._baseWorld || !tail._baseWorld)
				return null;
			var then:Number = Math.atan2(tail._baseWorld.y - head._baseWorld.y, tail._baseWorld.x - head._baseWorld.x);
			var now:Number = Math.atan2(tail._world.y - head._world.y, tail._world.x - head._world.x);
			var m:Matrix = new Matrix();
			m.translate(-head._baseWorld.x, -head._baseWorld.y);
			m.rotate(now - then);
			m.translate(head._world.x, head._world.y);
			return m;
		}

		/** Anchor `k`'s map: its bones' moves averaged by weight (null: it stays). */
		private function blend(joints:Array, k:int):Matrix
		{
			var list:Array = _anchors[k] as Array;
			if (!list || !list.length)
				return null;
			var sum:Matrix = new Matrix(0, 0, 0, 0, 0, 0);
			var total:Number = 0;
			for (var i:int = 0; i + 1 < list.length; i += 2)
			{
				var m:Matrix = move(joints, int(list[i]));
				if (!m)
					continue;
				var w:Number = Number(list[i + 1]);
				sum.a += w * m.a; sum.b += w * m.b; sum.c += w * m.c; sum.d += w * m.d;
				sum.tx += w * m.tx; sum.ty += w * m.ty;
				total += w;
			}
			if (total <= 0)
				return null;
			return new Matrix(sum.a / total, sum.b / total, sum.c / total, sum.d / total, sum.tx / total, sum.ty / total);
		}

		/** Contour `c`'s points bent: in the instance's space. */
		private function bent(c:Object, joints:Array):Array
		{
			var p:Array = c.points;
			var out:Array = [];
			var maps:Object = {};
			for (var j:int = 0; j * 2 + 1 < p.length; j++)
			{
				var k:int = c.first + int((j + 1) / 3);
				if (!(k in maps))
					maps[k] = blend(joints, k);
				var q:Point = new Point(p[j * 2], p[j * 2 + 1]);
				var m:Matrix = maps[k] as Matrix;
				if (m)
					q = _inverse.transformPoint(m.transformPoint(_base.transformPoint(q)));
				out.push(q);
			}
			return out;
		}

		/** A contour's cubics (points `q`) as path commands, each cubic four quadratics. */
		private static function path(q:Array, cmds:Vector.<int>, data:Vector.<Number>):void
		{
			if (!q.length)
				return;
			cmds.push(GraphicsPathCommand.MOVE_TO);
			data.push(q[0].x, q[0].y);
			for (var i:int = 0; i + 3 < q.length; i += 3)
				cubic(q[i], q[i + 1], q[i + 2], q[i + 3], 2, cmds, data);
		}

		private static function cubic(p0:Point, p1:Point, p2:Point, p3:Point, depth:int,
			cmds:Vector.<int>, data:Vector.<Number>):void
		{
			if (depth > 0)
			{
				var a:Point = mid(p0, p1), b:Point = mid(p1, p2), c:Point = mid(p2, p3);
				var d:Point = mid(a, b), e:Point = mid(b, c), m:Point = mid(d, e);
				cubic(p0, a, d, m, depth - 1, cmds, data);
				cubic(m, e, c, p3, depth - 1, cmds, data);
				return;
			}
			cmds.push(GraphicsPathCommand.CURVE_TO);
			data.push((3 * (p1.x + p2.x) - p0.x - p3.x) / 4, (3 * (p1.y + p2.y) - p0.y - p3.y) / 4, p3.x, p3.y);
		}

		private static function mid(a:Point, b:Point):Point
		{
			return new Point((a.x + b.x) / 2, (a.y + b.y) / 2);
		}

		/** `#rrggbb` or `#rrggbbaa` as [colour, alpha]. */
		private static function color(s:String):Array
		{
			if (!s || s.charAt(0) != "#")
				return [0, 1];
			var rgb:uint = uint("0x" + s.substr(1, 6));
			var alpha:Number = s.length >= 9 ? uint("0x" + s.substr(7, 2)) / 255 : 1;
			return [rgb, alpha];
		}

		/** Starts contour `c`'s fill and stroke. */
		private function begin(g:Graphics, c:Object):void
		{
			line(g, c.stroke);
			var f:XML = c.fill;
			var style:String = f ? String(f.@style) : "solid";
			if (style == "linearGradient" || style == "radialGradient")
			{
				var colors:Array = [], alphas:Array = [], ratios:Array = [];
				for each (var s:String in String(f.@colorArray).split(","))
				{
					if (s.charAt(0) != "#")
						continue;
					var ca:Array = color(s);
					colors.push(ca[0]);
					alphas.push(ca[1]);
				}
				for (var i:int = 0; i < colors.length; i++)
					ratios.push(colors.length > 1 ? Math.round(255 * i / (colors.length - 1)) : 0);
				var m:Matrix = matrix(f.Matrix[0]);
				if (m.a == 0 && m.b == 0 && m.c == 0 && m.d == 0)
				{
					// No usable matrix: across the contour's bounds.
					var b:Array = bounds(c.points);
					m = new Matrix();
					m.createGradientBox(b[2] - b[0], b[3] - b[1], 0, b[0], b[1]);
				}
				g.beginGradientFill(style == "radialGradient" ? GradientType.RADIAL : GradientType.LINEAR,
					colors, alphas, ratios, m);
			}
			else if (style == "bitmap" && bitmap(c))
			{
				// The bitmap where the shape put it, unsmoothed, tiled unless clipped: it stays
				// put as the outline bends (legacy 5.5's runtime). The
				// matrix maps twentieths of a pixel.
				var bm:Matrix = matrix(f.Matrix[0]);
				bm.a /= 20;
				bm.b /= 20;
				bm.c /= 20;
				bm.d /= 20;
				g.beginBitmapFill(c.bitmap, bm, String(f.@bitmapIsClipped) != "true", false);
			}
			else
			{
				var fc:Array = color(f && style != "bitmap" ? String(f.@color) : "#000000");
				g.beginFill(fc[0], fc[1]);
			}
		}

		/** Contour `c`'s bitmap, made once from its class; false when there is none. */
		private static function bitmap(c:Object):Boolean
		{
			if (!c.bitmap && c.className)
			{
				try
				{
					var k:Class = getDefinitionByName(c.className) as Class;
					c.bitmap = new k(0, 0) as BitmapData;
				}
				catch (e:Error)
				{
					c.bitmap = null;
				}
			}
			return c.bitmap != null;
		}

		private static function line(g:Graphics, s:XML):void
		{
			var t:Number = s ? Number(s.@thickness) : 0;
			var sc:Array = color(s ? String(s.@color) : "");
			if (!s || t <= 0 || sc[1] <= 0)
			{
				g.lineStyle();
				return;
			}
			var caps:String = String(s.@capType);
			g.lineStyle(t, sc[0], sc[1], String(s.@strokeHinting) == "true", String(s.@scaleType) || "normal",
				caps == "none" ? "none" : caps == "square" ? "square" : "round",
				String(s.@joinType) || "round", Number(s.@miterLimit) || 3);
		}

		private static function matrix(x:XML):Matrix
		{
			if (!x)
				return new Matrix(0, 0, 0, 0, 0, 0);
			return new Matrix(Number(x.@a), Number(x.@b), Number(x.@c), Number(x.@d), Number(x.@tx), Number(x.@ty));
		}

		private static function bounds(p:Array):Array
		{
			var b:Array = [Infinity, Infinity, -Infinity, -Infinity];
			for (var i:int = 0; i + 1 < p.length; i += 2)
			{
				b[0] = Math.min(b[0], p[i]); b[1] = Math.min(b[1], p[i + 1]);
				b[2] = Math.max(b[2], p[i]); b[3] = Math.max(b[3], p[i + 1]);
			}
			return b;
		}

		/** The bone whose segment is nearest container point `p`: its tail joint (its frame carries the bone). */
		internal function grab(joints:Array, p:Point):IKJoint
		{
			var best:IKJoint = null;
			var bestD:Number = Infinity;
			for (var b:int = 1; b < joints.length; b++)
			{
				var t:IKJoint = IKJoint(joints[b]);
				var h:IKJoint = t.parent;
				if (!h)
					continue;
				var dx:Number = t._world.x - h._world.x, dy:Number = t._world.y - h._world.y;
				var len2:Number = dx * dx + dy * dy;
				var u:Number = len2 > 0 ? ((p.x - h._world.x) * dx + (p.y - h._world.y) * dy) / len2 : 0;
				u = Math.max(0, Math.min(1, u));
				var ex:Number = h._world.x + u * dx - p.x, ey:Number = h._world.y + u * dy - p.y;
				var d:Number = ex * ex + ey * ey;
				if (d < bestD)
				{
					bestD = d;
					best = t;
				}
			}
			return best;
		}
	}
}
