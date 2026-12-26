//! Video class

use crate::avm1::Object;
use crate::avm1::activation::Activation;
use crate::avm1::error::Error;
use crate::avm1::object::NativeObject;
use crate::avm1::property_decl::{DeclContext, PropertyOrder, StaticDeclarations, SystemClass};
use crate::avm1::value::Value;
use crate::display_object::Video;

macro_rules! video_method {
    ( $fn: expr ) => {
        |activation, this, args| {
            if let Some(display_object) = this.as_display_object() {
                if let Some(video) = display_object.as_video() {
                    return $fn(video, activation, args);
                }
            }
            Ok(Value::Undefined)
        }
    };
}

const PROTO_DECLS: StaticDeclarations = declare_static_properties! {
    "attachVideo" => method(video_method!(attach_video); DONT_ENUM | DONT_DELETE | VERSION_6);
    "clear" => method(video_method!(clear); DONT_ENUM | DONT_DELETE | VERSION_6);
    "width" => property(video_method!(width));
    "height" => property(video_method!(height));
    "smoothing" => property(video_method!(smoothing), video_method!(set_smoothing));
    "deblocking" => property(video_method!(deblocking), video_method!(set_deblocking));
};

pub fn create_class<'gc>(
    context: &mut DeclContext<'_, 'gc>,
    super_proto: Object<'gc>,
) -> SystemClass<'gc> {
    let class = context.empty_class(super_proto, PropertyOrder::PrototypeFirst);
    context.define_properties_on(class.proto, PROTO_DECLS(context));
    class
}

pub fn attach_video<'gc>(
    video: Video<'gc>,
    activation: &mut Activation<'_, 'gc>,
    args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    let source = args
        .get(0)
        .cloned()
        .unwrap_or(Value::Undefined)
        .coerce_to_object_or_bare(activation)?;

    if let NativeObject::NetStream(ns) = source.native() {
        video.attach_netstream(activation.context, ns);
    } else if matches!(args.get(0), None | Some(Value::Undefined | Value::Null)) {
        video.detach(activation.context);
    } else {
        tracing::warn!("Cannot use object of type {:?} as video source", source);
    }

    Ok(Value::Undefined)
}

// SplashCraft: the rest of the class.

fn clear<'gc>(
    video: Video<'gc>,
    _activation: &mut Activation<'_, 'gc>,
    _args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    video.clear();
    Ok(Value::Undefined)
}

fn width<'gc>(
    video: Video<'gc>,
    _activation: &mut Activation<'_, 'gc>,
    _args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    Ok(video.video_size().0.into())
}

fn height<'gc>(
    video: Video<'gc>,
    _activation: &mut Activation<'_, 'gc>,
    _args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    Ok(video.video_size().1.into())
}

fn smoothing<'gc>(
    video: Video<'gc>,
    _activation: &mut Activation<'_, 'gc>,
    _args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    Ok(video.smoothing().into())
}

fn set_smoothing<'gc>(
    video: Video<'gc>,
    activation: &mut Activation<'_, 'gc>,
    args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    let on = args.get(0).unwrap_or(&Value::Undefined);
    video.set_smoothing(on.as_bool(activation.swf_version()));
    Ok(Value::Undefined)
}

fn deblocking<'gc>(
    video: Video<'gc>,
    _activation: &mut Activation<'_, 'gc>,
    _args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    Ok(video.deblocking().into())
}

fn set_deblocking<'gc>(
    video: Video<'gc>,
    activation: &mut Activation<'_, 'gc>,
    args: &[Value<'gc>],
) -> Result<Value<'gc>, Error<'gc>> {
    let value = args.get(0).unwrap_or(&Value::Undefined);
    video.set_deblocking(value.coerce_to_i32(activation)?);
    Ok(Value::Undefined)
}
