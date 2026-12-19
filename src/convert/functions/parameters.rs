#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_formal_parameter<'js, 'a>(
    parameter: &Object<'js>, kind: &str, outer: &Object<'js>, builder: &AstBuilder<'a>,
    options: &Options, positions: Option<&Positions>, context: &mut Context<'js>, depth: usize,
    path: &str, outer_path: &str,
) -> napi::Result<FormalParameter<'a>> {
    let (pattern, initializer, left) = if kind == "AssignmentPattern" {
        let left_path = format!("{path}.left");
        let left_value = parameter.get_named_property("left")?;
        let pattern = read_binding_pattern(
            left_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &left_path,
        )?;
        let left = cast_object(left_value, &left_path)?;
        let right = read_child_expression(
            parameter, "right", builder, options, positions, context, depth, path,
        )?;
        (
            pattern,
            Some(oxc_allocator::Box::new_in(right, builder)),
            Some((left, left_path)),
        )
    } else {
        (
            read_binding_pattern_object(
                parameter, kind, builder, options, positions, context, depth, path,
            )?,
            None,
            None,
        )
    };
    let annotation: Unknown<'js> = parameter.get_named_property("typeAnnotation")?;
    let (annotation, annotation_path) = match left {
        Some((left, left_path))
            if matches!(
                annotation.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) =>
        {
            (
                left.get_named_property("typeAnnotation")?,
                format!("{left_path}.typeAnnotation"),
            )
        }
        _ => (annotation, format!("{path}.typeAnnotation")),
    };
    Ok(FormalParameter::new(
        read_span(outer, outer_path, positions)?,
        read_decorators(
            outer, builder, options, positions, context, depth, outer_path,
        )?,
        pattern,
        read_ts_annotation(
            annotation,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &annotation_path,
        )?,
        initializer,
        parameter.get::<bool>("optional")?.unwrap_or(false),
        read_accessibility(outer, outer_path)?,
        outer.get::<bool>("readonly")?.unwrap_or(false),
        outer.get::<bool>("override")?.unwrap_or(false),
        builder,
    ))
}

pub(in crate::convert) fn read_formal_parameter_items<'js, 'a>(
    params_array: Array<'js>, first: u32, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    parameter_kind: FormalParameterKind,
) -> napi::Result<oxc_allocator::Box<'a, FormalParameters<'a>>> {
    if usize::try_from(params_array.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.params: array exceeds node budget"
        )));
    }
    let mut params = ArenaVec::new_in(builder);
    let mut rest = None;
    for index in first..params_array.len() {
        let item_path = format!("{path}.params[{index}]");
        if !params_array.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value = params_array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing parameter")))?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result: napi::Result<()> = (|| {
            let item = cast_object(value, &item_path)?;
            let kind = read_required_string(&item, "type", &item_path)?;
            if kind == "RestElement" {
                let annotation = read_ts_annotation(
                    item.get_named_property("typeAnnotation")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.typeAnnotation"),
                )?;
                if index + 1 != params_array.len() || rest.is_some() {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}: rest parameter must be last and unique"
                    )));
                }
                let item_span = read_span(&item, &item_path, positions)?;
                let argument = read_binding_pattern(
                    item.get_named_property("argument")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.argument"),
                )?;
                let binding_rest = BindingRestElement::new(item_span, argument, builder);
                rest = Some(FormalParameterRest::boxed(
                    item_span,
                    read_decorators(
                        &item,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &item_path,
                    )?,
                    binding_rest,
                    annotation,
                    builder,
                ));
            } else if kind == "TSParameterProperty" {
                let parameter_path = format!("{item_path}.parameter");
                let value = item.get_named_property("parameter")?;
                context.enter(value, options.max_nodes, &parameter_path)?;
                let result = (|| {
                    let parameter = cast_object(value, &parameter_path)?;
                    let kind = read_required_string(&parameter, "type", &parameter_path)?;
                    if !matches!(kind.as_str(), "Identifier" | "AssignmentPattern") {
                        return Err(napi::Error::from_reason(format!(
                            "{parameter_path}.type: expected Identifier or AssignmentPattern"
                        )));
                    }
                    read_formal_parameter(
                        &parameter,
                        &kind,
                        &item,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &parameter_path,
                        &item_path,
                    )
                })();
                context.leave();
                params.push(result?);
            } else {
                params.push(read_formal_parameter(
                    &item, &kind, &item, builder, options, positions, context, depth, &item_path,
                    &item_path,
                )?);
            }
            Ok(())
        })();
        context.leave();
        result?;
    }
    Ok(FormalParameters::boxed(
        span,
        parameter_kind,
        params,
        rest,
        builder,
    ))
}
