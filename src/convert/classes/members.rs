#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_class_property_key<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<PropertyKey<'a>> {
    let object = cast_object(value, path)?;
    if read_required_string(&object, "type", path)? == "PrivateIdentifier" {
        let span = read_span(&object, path, positions)?;
        let name = read_required_string(&object, "name", path)?;
        return Ok(PropertyKey::new_private_identifier(
            span,
            builder.allocator().alloc_str(&name),
            builder,
        ));
    }
    read_property_key(value, builder, options, positions, context, depth, path)
}

pub(in crate::convert) fn read_type_arguments<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<oxc_allocator::Box<'a, TSTypeParameterInstantiation<'a>>>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        return Ok(None);
    }
    let path = format!("{path}.{field}");
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, &path)?;
    let result = (|| {
        let obj = cast_object(value, &path)?;
        if read_required_string(&obj, "type", &path)? != "TSTypeParameterInstantiation" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected TSTypeParameterInstantiation"
            )));
        }
        let params: Array = obj.get_named_property("params")?;
        if params.len() as usize > options.max_nodes {
            return Err(napi::Error::from_reason(format!(
                "{path}.params: array exceeds node budget"
            )));
        }
        let mut arguments = ArenaVec::new_in(builder);
        for index in 0..params.len() {
            let item_path = format!("{path}.params[{index}]");
            let value = params.get(index)?.ok_or_else(|| {
                napi::Error::from_reason(format!("{item_path}: missing type argument"))
            })?;
            arguments.push(read_ts_type(
                value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &item_path,
            )?);
        }
        Ok(Some(TSTypeParameterInstantiation::boxed(
            read_span(&obj, &path, positions)?,
            arguments,
            builder,
        )))
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_accessibility<'js>(
    obj: &Object<'js>, path: &str,
) -> napi::Result<Option<TSAccessibility>> {
    let value: Unknown<'js> = obj.get_named_property("accessibility")?;
    if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        return Ok(None);
    }
    match read_required_string(obj, "accessibility", path)?.as_str() {
        "public" => Ok(Some(TSAccessibility::Public)),
        "protected" => Ok(Some(TSAccessibility::Protected)),
        "private" => Ok(Some(TSAccessibility::Private)),
        kind => Err(napi::Error::from_reason(format!(
            "{path}.accessibility: unsupported accessibility `{kind}`"
        ))),
    }
}

pub(in crate::convert) fn read_decorators<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, Decorator<'a>>> {
    let value: Unknown<'js> = obj.get_named_property("decorators")?;
    let mut decorators = ArenaVec::new_in(builder);
    if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        return Ok(decorators);
    }
    let items: Array<'js> = obj.get_named_property("decorators")?;
    if items.len() as usize > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.decorators: array exceeds node budget"
        )));
    }
    for index in 0..items.len() {
        let path = format!("{path}.decorators[{index}]");
        let value = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{path}: missing decorator")))?;
        context.enter(value, options.max_nodes, &path)?;
        let result = (|| {
            let obj = cast_object(value, &path)?;
            if read_required_string(&obj, "type", &path)? != "Decorator" {
                return Err(napi::Error::from_reason(format!(
                    "{path}.type: expected Decorator"
                )));
            }
            let expression = read_child_expression(
                &obj,
                "expression",
                builder,
                options,
                positions,
                context,
                depth + 1,
                &path,
            )?;
            Ok(Decorator::new(
                read_span(&obj, &path, positions)?,
                expression,
                builder,
            ))
        })();
        context.leave();
        decorators.push(result?);
    }
    Ok(decorators)
}
