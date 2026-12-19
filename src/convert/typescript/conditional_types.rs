#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_conditional_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let check_type = read_ts_type(
        obj.get_named_property("checkType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.checkType"),
    )?;
    let extends_type = read_ts_type(
        obj.get_named_property("extendsType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.extendsType"),
    )?;
    let true_type = read_ts_type(
        obj.get_named_property("trueType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.trueType"),
    )?;
    let false_type = read_ts_type(
        obj.get_named_property("falseType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.falseType"),
    )?;
    Ok(TSType::new_ts_conditional_type(
        span,
        check_type,
        extends_type,
        true_type,
        false_type,
        builder,
    ))
}

pub(in crate::convert) fn read_ts_parenthesized_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let type_annotation = read_ts_type(
        obj.get_named_property("typeAnnotation")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.typeAnnotation"),
    )?;
    Ok(TSType::new_ts_parenthesized_type(
        span,
        type_annotation,
        builder,
    ))
}

pub(in crate::convert) fn read_ts_union_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let types = read_ts_type_list(
        obj.get_named_property("types")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.types"),
    )?;
    Ok(TSType::new_ts_union_type(span, types, builder))
}

pub(in crate::convert) fn read_ts_intersection_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let types = read_ts_type_list(
        obj.get_named_property("types")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.types"),
    )?;
    Ok(TSType::new_ts_intersection_type(span, types, builder))
}

pub(in crate::convert) fn read_leaf_type<'a>(
    kind: &str, span: Span, builder: &AstBuilder<'a>,
) -> Option<TSType<'a>> {
    Some(match kind {
        "TSAnyKeyword" => TSType::new_ts_any_keyword(span, builder),
        "TSBigIntKeyword" => TSType::new_ts_big_int_keyword(span, builder),
        "TSBooleanKeyword" => TSType::new_ts_boolean_keyword(span, builder),
        "TSIntrinsicKeyword" => TSType::new_ts_intrinsic_keyword(span, builder),
        "TSNeverKeyword" => TSType::new_ts_never_keyword(span, builder),
        "TSNullKeyword" => TSType::new_ts_null_keyword(span, builder),
        "TSNumberKeyword" => TSType::new_ts_number_keyword(span, builder),
        "TSObjectKeyword" => TSType::new_ts_object_keyword(span, builder),
        "TSStringKeyword" => TSType::new_ts_string_keyword(span, builder),
        "TSSymbolKeyword" => TSType::new_ts_symbol_keyword(span, builder),
        "TSUndefinedKeyword" => TSType::new_ts_undefined_keyword(span, builder),
        "TSUnknownKeyword" => TSType::new_ts_unknown_keyword(span, builder),
        "TSVoidKeyword" => TSType::new_ts_void_keyword(span, builder),
        "TSThisType" => TSType::new_ts_this_type(span, builder),
        _ => return None,
    })
}
