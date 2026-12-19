#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_required_string<'js>(
    obj: &Object<'js>, field: &str, path: &str,
) -> napi::Result<String> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    match value.get_type()? {
        ValueType::String => {
            // SAFETY: the N-API value type was checked immediately above.
            unsafe { value.cast() }
        }
        ValueType::Undefined => Err(napi::Error::from_reason(format!(
            "{path}.{field}: missing required field"
        ))),
        actual => Err(napi::Error::from_reason(format!(
            "{path}.{field}: expected String, got {actual}"
        ))),
    }
}

pub(in crate::convert) fn cast_object<'js>(
    value: Unknown<'js>, path: &str,
) -> napi::Result<Object<'js>> {
    if value.get_type()? != ValueType::Object {
        return Err(napi::Error::from_reason(format!("{path}: expected object")));
    }
    unsafe { value.cast() }
}
