//! `adobe.utils` namespace

use crate::avm2::function::FunctionArgs;
use crate::avm2::parameters::ParametersExt;
use crate::avm2::{Activation, Error, Value};
use crate::external::ExternalInterface;
use crate::string::AvmString;

/// Implements `adobe.utils.MMExecute`: the script handed to the host's
/// `ExternalInterfaceProvider::mm_execute`, its result returned ("" without a host).
pub fn mm_execute<'gc>(
    activation: &mut Activation<'_, 'gc>,
    _this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let script = args.get_string(activation, 0).to_string();
    let result = ExternalInterface::mm_execute(activation.context, &script).unwrap_or_default();
    Ok(AvmString::new_utf8(activation.gc(), result).into())
}
