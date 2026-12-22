# fl.ik — SplashCraft's runtime inverse kinematics library

Written for SplashCraft (not a copy): the public API of the `fl.ik` package that published
movies use (`IKManager`, `IKArmature`, `IKBone`, `IKJoint`, `IKMover`, `IKEvent`), behaving as
documented for runtime armatures. A movie with a Runtime armature calls

    fl.ik.IKManager.trackIKArmature(fl.ik.IKManager.loadXMLFromStringForArmature(xml, this));

from its timeline class's constructor, `xml` being the armature as a `<BridgeTree>`. Instances of
the armature can then be dragged with the mouse, the bones following by cyclic coordinate descent
within their joints' limits; `IKMover` moves a joint toward a point from code.

Shape armatures (`<ShapeTree>`, `IKShape`): each bone turns on its own about its head joint
(by the head joint's rotation settings) and carries the outline's points bound to it, a point
following several bones moving by the weighted average of their moves; the outline is drawn
into the shape's container sprite (non-zero fill, holes cut) once it first moves.

Translation joints slide along their parent's axes toward the target, within their limits
(legacy 5.5's runtime slides erratically). Springs don't act at run time, as in legacy 5.5's
runtime.

In shapes, dashed strokes are drawn solid and bitmap fills stay where the shape put them
(unsmoothed, tiled unless clipped, made from the class the contour's `className` names), as
legacy 5.5's runtime draws them.
