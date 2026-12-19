#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_signature_this<'js, 'a>(
    params: &Array<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<oxc_allocator::Box<'a, TSThisParameter<'a>>>> {
    let Some(first) = params.get::<Unknown>(0)? else {
        return Ok(None);
    };
    let first_path = format!("{path}.params[0]");
    let first_obj = cast_object(first, &first_path)?;
    if read_required_string(&first_obj, "type", &first_path)? != "Identifier"
        || read_required_string(&first_obj, "name", &first_path)? != "this"
    {
        return Ok(None);
    }
    context.enter(first, options.max_nodes, &first_path)?;
    let result = (|| {
        let span = read_span(&first_obj, &first_path, positions)?;
        let this_span = Span::new(span.start, span.start.saturating_add(4).min(span.end));
        let annotation = read_ts_annotation(
            first_obj.get_named_property("typeAnnotation")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{first_path}.typeAnnotation"),
        )?;
        Ok(Some(TSThisParameter::boxed(
            span, this_span, annotation, builder,
        )))
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_ts_annotation<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<oxc_allocator::Box<'a, TSTypeAnnotation<'a>>>> {
    if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        return Ok(None);
    }
    let obj = cast_object(value, path)?;
    if read_required_string(&obj, "type", path)? != "TSTypeAnnotation" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected TSTypeAnnotation"
        )));
    }
    let span = read_span(&obj, path, positions)?;
    let annotation = read_ts_type(
        obj.get_named_property("typeAnnotation")?,
        builder,
        options,
        positions,
        context,
        depth,
        &format!("{path}.typeAnnotation"),
    )?;
    Ok(Some(TSTypeAnnotation::boxed(span, annotation, builder)))
}

pub(in crate::convert) fn read_ts_type<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, path)?;
    let result = read_ts_type_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    result
}

pub(in crate::convert) fn read_ts_type_list<'js, 'a>(
    items: Array<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, TSType<'a>>> {
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: array exceeds node budget"
        )));
    }
    let mut types = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}[{index}]");
        let item = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing type")))?;
        types.push(read_ts_type(
            item, builder, options, positions, context, depth, &item_path,
        )?);
    }
    Ok(types)
}

pub(in crate::convert) fn read_ts_tuple_element<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTupleElement<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        let span = read_span(&obj, path, positions)?;
        let kind = read_required_string(&obj, "type", path)?;
        if matches!(kind.as_str(), "TSOptionalType" | "TSRestType") {
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            return Ok(if kind == "TSOptionalType" {
                TSTupleElement::new_ts_optional_type(span, annotation, builder)
            } else {
                TSTupleElement::new_ts_rest_type(span, annotation, builder)
            });
        }
        read_ts_type_object(
            &obj, &kind, span, builder, options, positions, context, depth, path,
        )
        .map(TSTupleElement::from)
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_ts_type_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    let kind = read_required_string(&obj, "type", path)?;
    read_ts_type_object(
        &obj, &kind, span, builder, options, positions, context, depth, path,
    )
}

pub(in crate::convert) fn read_ts_type_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    if let Some(leaf) = read_leaf_type(kind, span, builder) {
        return Ok(leaf);
    }
    if let Some(result) = read_ts_type_composite(
        kind, obj, span, builder, options, positions, context, depth, path,
    )? {
        return Ok(result);
    }
    if let Some(result) = read_ts_type_tuple_operator(
        kind, obj, span, builder, options, positions, context, depth, path,
    )? {
        return Ok(result);
    }
    if let Some(result) = read_ts_type_literal_import(
        kind, obj, span, builder, options, positions, context, depth, path,
    )? {
        return Ok(result);
    }
    if let Some(result) = read_ts_type_predicate_template(
        kind, obj, span, builder, options, positions, context, depth, path,
    )? {
        return Ok(result);
    }
    if let Some(result) = read_ts_type_mapped(
        kind, obj, span, builder, options, positions, context, depth, path,
    )? {
        return Ok(result);
    }
    if let Some(result) = read_ts_type_reference(
        kind, obj, span, builder, options, positions, context, depth, path,
    )? {
        return Ok(result);
    }
    Err(napi::Error::from_reason(format!(
        "{path}.type: unsupported TypeScript type `{kind}`"
    )))
}
