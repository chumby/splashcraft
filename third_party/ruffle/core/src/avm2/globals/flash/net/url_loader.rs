//! `flash.net.URLLoader` native function definitions

use crate::avm2::activation::Activation;
use crate::avm2::function::FunctionArgs;
use crate::avm2::globals::flash::display::loader::request_from_url_request;
use crate::avm2::globals::slots::flash_net_url_loader as slots;
use crate::avm2::parameters::ParametersExt;
use crate::avm2::value::Value;
use crate::avm2::{Error, Object, TObject as _};

/// Native function definition for `URLLoader.load`
pub fn load<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    let request = args.get_object(activation, 0, "request")?;

    spawn_fetch(activation, this, request)
}

fn spawn_fetch<'gc>(
    activation: &mut Activation<'_, 'gc>,
    loader_object: Object<'gc>,
    url_request: Object<'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let request = request_from_url_request(activation, url_request)?;

    // SplashCraft: an earlier loading is given up.
    let loading = loader_object.get_slot(slots::_LOADING).as_i32() + 1;
    loader_object.set_slot(slots::_LOADING, loading.into(), activation)?;

    let future = crate::loader::load_data_into_url_loader(
        activation.context,
        loader_object.as_script_object().unwrap(),
        request,
    );
    activation.context.navigator.spawn_future(future);
    Ok(Value::Undefined)
}
