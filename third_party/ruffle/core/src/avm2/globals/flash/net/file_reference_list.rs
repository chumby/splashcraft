//! `flash.net.FileReferenceList` (SplashCraft: browse for several files).

use crate::avm2::error::make_error_2041;
use crate::avm2::function::FunctionArgs;
use crate::avm2::globals::flash::net::file_reference::file_filters;
use crate::avm2::{Activation, Error, Value};

pub fn browse_internal<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();
    let filters = file_filters(activation, &args)?;
    match activation
        .context
        .ui
        .display_file_open_dialog_multiple(filters)
    {
        Some(dialog) => {
            let process = crate::loader::select_multi_file_dialog_avm2(
                activation.context,
                this.as_script_object().unwrap(),
                dialog,
            );
            activation.context.navigator.spawn_future(process);
            Ok(true.into())
        }
        None => Err(make_error_2041(activation)),
    }
}
