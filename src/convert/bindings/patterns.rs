#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_binding_identifier<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, _depth: usize, path: &str,
) -> napi::Result<BindingIdentifier<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "Identifier" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected Identifier"
            )));
        }
        let span = read_span(&obj, path, positions)?;
        let name = read_required_string(&obj, "name", path)?;
        Ok(BindingIdentifier::new(
            span,
            builder.allocator().alloc_str(&name),
            builder,
        ))
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_binding_pattern<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<BindingPattern<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        let kind = read_required_string(&obj, "type", path)?;
        read_binding_pattern_object(
            &obj, &kind, builder, options, positions, context, depth, path,
        )
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_binding_pattern_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<BindingPattern<'a>> {
    let span = read_span(obj, path, positions)?;
    context.record_operand_end(span);
    match kind {
        "Identifier" => {
            let name = read_required_string(obj, "name", path)?;
            Ok(BindingPattern::new_binding_identifier(
                span,
                builder.allocator().alloc_str(&name),
                builder,
            ))
        }
        "AssignmentPattern" => {
            let left = read_binding_pattern(
                obj.get_named_property("left")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.left"),
            )?;
            let right = read_expression(
                obj.get_named_property("right")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.right"),
            )?;
            Ok(BindingPattern::new_assignment_pattern(
                span, left, right, builder,
            ))
        }
        "ArrayPattern" => {
            let items: Array<'js> = obj.get_named_property("elements")?;
            if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
                return Err(napi::Error::from_reason(format!(
                    "{path}.elements: array exceeds node budget"
                )));
            }
            let mut elements = ArenaVec::new_in(builder);
            let mut element_spans = Vec::new();
            let mut rest = None;
            for index in 0..items.len() {
                let item_path = format!("{path}.elements[{index}]");
                if !items.has_element(index)? {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}: sparse array hole"
                    )));
                }
                let item: Unknown<'js> = items.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing element"))
                })?;
                if item.get_type()? == ValueType::Null {
                    element_spans.push(None);
                    elements.push(ArrayPatternElement::new_elision(Span::empty(0), builder));
                    continue;
                }
                let item_obj = cast_object(item, &item_path)?;
                let item_kind = read_required_string(&item_obj, "type", &item_path)?;
                if item_kind == "RestElement" {
                    if index + 1 != items.len() || rest.is_some() {
                        return Err(napi::Error::from_reason(format!(
                            "{item_path}: rest element must be last"
                        )));
                    }
                    context.enter(item, options.max_nodes, &item_path)?;
                    let result = (|| {
                        let rspan = read_span(&item_obj, &item_path, positions)?;
                        let arg = read_binding_pattern(
                            item_obj.get_named_property("argument")?,
                            builder,
                            options,
                            positions,
                            context,
                            depth + 1,
                            &format!("{item_path}.argument"),
                        )?;
                        Ok::<_, napi::Error>((
                            rspan,
                            BindingRestElement::boxed(rspan, arg, builder),
                        ))
                    })();
                    context.leave();
                    let (rspan, rest_element) = result?;
                    element_spans.push(Some(rspan));
                    rest = Some(rest_element);
                } else {
                    let pattern = read_binding_pattern(
                        item,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &item_path,
                    )?;
                    element_spans.push(Some(pattern.span()));
                    elements.push(ArrayPatternElement::from(pattern));
                }
            }
            if element_spans.iter().any(Option::is_none) {
                if let Some(positions) = positions {
                    for (index, elision_span) in
                        positions.array_elision_spans(span, &element_spans, path)?
                    {
                        if let ArrayPatternElement::Elision(elision) = &mut elements[index] {
                            elision.span = elision_span;
                        }
                    }
                }
            }
            Ok(BindingPattern::new_array_pattern(
                span, elements, rest, builder,
            ))
        }
        "ObjectPattern" => {
            let items: Array<'js> = obj.get_named_property("properties")?;
            if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
                return Err(napi::Error::from_reason(format!(
                    "{path}.properties: array exceeds node budget"
                )));
            }
            let mut properties = ArenaVec::new_in(builder);
            let mut rest = None;
            for index in 0..items.len() {
                let item_path = format!("{path}.properties[{index}]");
                if !items.has_element(index)? {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}: sparse array hole"
                    )));
                }
                let item: Unknown<'js> = items.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing property"))
                })?;
                let item_obj = cast_object(item, &item_path)?;
                let item_kind = read_required_string(&item_obj, "type", &item_path)?;
                if item_kind == "RestElement" {
                    if index + 1 != items.len() || rest.is_some() {
                        return Err(napi::Error::from_reason(format!(
                            "{item_path}: rest property must be last"
                        )));
                    }
                    let rspan = read_span(&item_obj, &item_path, positions)?;
                    let arg = read_binding_pattern(
                        item_obj.get_named_property("argument")?,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &format!("{item_path}.argument"),
                    )?;
                    rest = Some(BindingRestElement::boxed(rspan, arg, builder));
                } else if item_kind == "Property" {
                    let pspan = read_span(&item_obj, &item_path, positions)?;
                    let key = read_property_key(
                        item_obj.get_named_property("key")?,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &format!("{item_path}.key"),
                    )?;
                    let value = read_binding_pattern(
                        item_obj.get_named_property("value")?,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &format!("{item_path}.value"),
                    )?;
                    properties.push(BindingProperty::new(
                        pspan,
                        key,
                        value,
                        item_obj.get::<bool>("shorthand")?.unwrap_or(false),
                        builder,
                    ));
                } else {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.type: expected Property or RestElement"
                    )));
                }
            }
            Ok(BindingPattern::new_object_pattern(
                span, properties, rest, builder,
            ))
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported binding pattern `{other}`"
        ))),
    }
}
