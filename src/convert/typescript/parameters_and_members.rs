#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_type_parameter<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, TSTypeParameter<'a>>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    if read_required_string(&obj, "type", path)? != "TSTypeParameter" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected TSTypeParameter"
        )));
    }
    let name_value = obj.get_named_property("name")?;
    let name_path = format!("{path}.name");
    let name_obj = cast_object(name_value, &name_path)?;
    if read_required_string(&name_obj, "type", &name_path)? != "Identifier" {
        return Err(napi::Error::from_reason(format!(
            "{name_path}.type: expected Identifier"
        )));
    }
    let name = BindingIdentifier::new(
        read_span(&name_obj, &name_path, positions)?,
        builder
            .allocator()
            .alloc_str(&read_required_string(&name_obj, "name", &name_path)?),
        builder,
    );
    let constraint_value: Unknown<'js> = obj.get_named_property("constraint")?;
    let constraint = if matches!(
        constraint_value.get_type()?,
        ValueType::Null | ValueType::Undefined
    ) {
        None
    } else {
        Some(read_ts_type(
            constraint_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.constraint"),
        )?)
    };
    let default_value: Unknown<'js> = obj.get_named_property("default")?;
    let default = if matches!(
        default_value.get_type()?,
        ValueType::Null | ValueType::Undefined
    ) {
        None
    } else {
        Some(read_ts_type(
            default_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.default"),
        )?)
    };
    Ok(TSTypeParameter::boxed(
        span,
        name,
        constraint,
        default,
        obj.get::<bool>("in")?.unwrap_or(false),
        obj.get::<bool>("out")?.unwrap_or(false),
        obj.get::<bool>("const")?.unwrap_or(false),
        builder,
    ))
}

pub(in crate::convert) fn read_ts_import_qualifier<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSImportTypeQualifier<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        let span = read_span(&obj, path, positions)?;
        match read_required_string(&obj, "type", path)?.as_str() {
            "Identifier" => Ok(TSImportTypeQualifier::new_identifier(
                span,
                Ident::from_str_in(&read_required_string(&obj, "name", path)?, builder),
                builder,
            )),
            "TSQualifiedName" => {
                let left = read_ts_import_qualifier(
                    obj.get_named_property("left")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.left"),
                )?;
                let right_path = format!("{path}.right");
                let right_obj = cast_object(obj.get_named_property("right")?, &right_path)?;
                if read_required_string(&right_obj, "type", &right_path)? != "Identifier" {
                    return Err(napi::Error::from_reason(format!(
                        "{right_path}.type: expected Identifier"
                    )));
                }
                let right = IdentifierName::new(
                    read_span(&right_obj, &right_path, positions)?,
                    Ident::from_str_in(
                        &read_required_string(&right_obj, "name", &right_path)?,
                        builder,
                    ),
                    builder,
                );
                Ok(TSImportTypeQualifier::new_qualified_name(
                    span, left, right, builder,
                ))
            }
            other => Err(napi::Error::from_reason(format!(
                "{path}.type: unsupported import type qualifier `{other}`"
            ))),
        }
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_ts_members<'js, 'a>(
    members: Array<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, TSSignature<'a>>> {
    if usize::try_from(members.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: array exceeds node budget"
        )));
    }
    let mut signatures = ArenaVec::new_in(builder);
    for index in 0..members.len() {
        let member_path = format!("{path}[{index}]");
        if !members.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{member_path}: sparse array hole"
            )));
        }
        let member = members
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{member_path}: missing signature")))?;
        context.enter(member, options.max_nodes, &member_path)?;
        let result = read_ts_member(
            member,
            builder,
            options,
            positions,
            context,
            depth,
            &member_path,
        );
        context.leave();
        signatures.push(result?);
    }
    Ok(signatures)
}
