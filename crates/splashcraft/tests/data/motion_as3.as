import fl.motion.AnimatorFactory;
import fl.motion.MotionBase;
import fl.motion.Motion;
import flash.filters.*;
import flash.geom.Point;
var __motion_ball:MotionBase;
if(__motion_ball == null) {
    __motion_ball = new Motion();
    __motion_ball.duration = 30;

    // Call overrideTargetTransform to prevent the scale, skew,
    // or rotation values from being made relative to the target
    // object's original transform.
    // __motion_ball.overrideTargetTransform();

    // The following calls to addPropertyArray assign data values
    // for each tweened property. There is one value in the Array
    // for every frame in the tween, or fewer if the last value
    // remains the same for the rest of the frames.
    __motion_ball.addPropertyArray("x", [0,6.89655,13.7931,20.6828,27.5862,34.4828,41.3724,48.2759,55.1724,62.069,68.9655,75.8552,82.7517,89.6552,96.5517,103.448,110.345,117.241,124.138,131.034,137.931,144.828,151.717,158.621,165.51,172.407,179.31,186.207,193.103,200]);
    __motion_ball.addPropertyArray("y", [0,3.44828,6.89655,10.3414,13.7931,17.2414,20.6862,24.1379,27.5862,31.0345,34.4828,37.9276,41.3759,44.8276,48.2759,51.7241,55.1724,58.6207,62.069,65.5172,68.9655,72.4138,75.8586,79.3103,82.7552,86.2034,89.6552,93.1034,96.5517,100]);
    __motion_ball.addPropertyArray("scaleX", [1.000000,1.015783,1.031567,1.047350,1.063134,1.078917,1.094700,1.110484,1.126267,1.142050,1.157834,1.173617,1.189401,1.205184,1.220967,1.236751,1.252534,1.268317,1.284101,1.299884,1.315668,1.331451,1.347234,1.363018,1.378801,1.394584,1.410368,1.426151,1.441935,1.457718]);
    __motion_ball.addPropertyArray("scaleY", [1.000000,1.015783,1.031567,1.047350,1.063134,1.078917,1.094700,1.110484,1.126267,1.142050,1.157834,1.173617,1.189401,1.205184,1.220967,1.236751,1.252534,1.268317,1.284101,1.299884,1.315668,1.331451,1.347234,1.363018,1.378801,1.394584,1.410368,1.426151,1.441935,1.457718]);
    __motion_ball.addPropertyArray("skewX", [0,1.0677,2.13541,3.20311,4.27081,5.33852,6.40622,7.47392,8.54163,9.60933,10.677,11.7447,12.8124,13.8801,14.9478,16.0155,17.0833,18.151,19.2187,20.2864,21.3541,22.4218,23.4895,24.5572,25.6249,26.6926,27.7603,28.828,29.8957,30.9634]);
    __motion_ball.addPropertyArray("skewY", [0,-1.0677,-2.13541,-3.20311,-4.27081,-5.33852,-6.40622,-7.47392,-8.54163,-9.60933,-10.677,-11.7447,-12.8124,-13.8801,-14.9478,-16.0155,-17.0833,-18.151,-19.2187,-20.2864,-21.3541,-22.4218,-23.4895,-24.5572,-25.6249,-26.6926,-27.7603,-28.828,-29.8957,-30.9634]);
    __motion_ball.addPropertyArray("rotationConcat", [0,3,6,9,12,15,18,21,24,27,30,33,36,39,42,45]);
    __motion_ball.addPropertyArray("blendMode", ["normal"]);
    __motion_ball.addPropertyArray("cacheAsBitmap", [false]);
    __motion_ball.addPropertyArray("opaqueBackground", [null]);
    __motion_ball.addPropertyArray("visible", [true]);
    __motion_ball.addPropertyArray("alphaMultiplier", [1.000000,0.975862,0.951724,0.927586,0.903448,0.879310,0.855172,0.831034,0.806897,0.782759,0.758621,0.734483,0.710345,0.686207,0.662069,0.637931,0.613793,0.589655,0.565517,0.541379,0.517241,0.493103,0.468966,0.444828,0.420690,0.396552,0.372414,0.348276,0.324138,0.300000]);

    // This call to initFilters supplies the Motion with an Array
    // of the fully-qualified class names of the filters in the
    // target's DisplayObject.filters list, in the same order and
    // indices.
    __motion_ball.initFilters(["flash.filters.BlurFilter"], [0], -1, -1);

    // The following calls to addFilterPropertyArray assign data
    // values for each tweened filter's properties.
    __motion_ball.addFilterPropertyArray(0, "blurX", [5,5.75,6.5,7.25,8,8.75,9.5,10.25,11,11.75,12.5,13.25,14,14.75,15.5,16.25,17,17.75,18.5,19.25,20], -1, -1);
    __motion_ball.addFilterPropertyArray(0, "blurY", [5], -1, -1);
    __motion_ball.addFilterPropertyArray(0, "quality", [BitmapFilterQuality.LOW], -1, -1);

    // Create an AnimatorFactory instance, which will manage
    // targets for its corresponding Motion.
    var __animFactory_ball:AnimatorFactory = new AnimatorFactory(__motion_ball);
    __animFactory_ball.transformationPoint = new Point(0.500000, 0.500000);

    // Call the addTarget function on the AnimatorFactory
    // instance to target a DisplayObject with this Motion.
    // The second parameter is the number of times the animation
    // will play - the default value of 0 means it will loop.
    // __animFactory_ball.addTarget(<instance name goes here>, 0);
}
