#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_member<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSSignature<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    match read_required_string(&obj, "type", path)?.as_str() {
        "TSPropertySignature" => {
            let (key, computed) =
                read_ts_signature_key(&obj, builder, options, positions, context, depth, path)?;
            let annotation = read_ts_annotation(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            Ok(TSSignature::new_ts_property_signature(
                span,
                computed,
                obj.get::<bool>("optional")?.unwrap_or(false),
                obj.get::<bool>("readonly")?.unwrap_or(false),
                key,
                annotation,
                builder,
            ))
        }
        "TSIndexSignature" => {
            let parameters: Array<'js> = obj.get_named_property("parameters")?;
            let parameter_path = format!("{path}.parameters[0]");
            if parameters.len() != 1 {
                return Err(napi::Error::from_reason(format!(
                    "{path}.parameters: expected one index parameter"
                )));
            }
            let value = parameters.get(0)?.ok_or_else(|| {
                napi::Error::from_reason(format!("{parameter_path}: missing parameter"))
            })?;
            context.enter(value, options.max_nodes, &parameter_path)?;
            let parameter = (|| {
                let parameter = cast_object(value, &parameter_path)?;
                if read_required_string(&parameter, "type", &parameter_path)? != "Identifier" {
                    return Err(napi::Error::from_reason(format!(
                        "{parameter_path}.type: expected Identifier"
                    )));
                }
                let annotation_path = format!("{parameter_path}.typeAnnotation");
                let annotation = read_ts_annotation(
                    parameter.get_named_property("typeAnnotation")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 2,
                    &annotation_path,
                )?
                .ok_or_else(|| {
                    napi::Error::from_reason(format!(
                        "{annotation_path}: expected TSTypeAnnotation"
                    ))
                })?;
                let name = read_required_string(&parameter, "name", &parameter_path)?;
                Ok(TSIndexSignatureName::new(
                    read_span(&parameter, &parameter_path, positions)?,
                    Ident::from_str_in(&name, builder),
                    annotation,
                    builder,
                ))
            })();
            context.leave();
            let parameter = parameter?;
            let annotation_path = format!("{path}.typeAnnotation");
            let annotation = read_ts_annotation(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &annotation_path,
            )?
            .ok_or_else(|| {
                napi::Error::from_reason(format!("{annotation_path}: expected TSTypeAnnotation"))
            })?;
            Ok(TSSignature::new_ts_index_signature(
                span,
                parameter,
                annotation,
                obj.get::<bool>("readonly")?.unwrap_or(false),
                obj.get::<bool>("static")?.unwrap_or(false),
                builder,
            ))
        }
        kind @ ("TSCallSignatureDeclaration"
        | "TSConstructSignatureDeclaration"
        | "TSMethodSignature") => {
            let params = obj.get_named_property("params")?;
            let this_param = if kind != "TSConstructSignatureDeclaration" {
                read_ts_signature_this(&params, builder, options, positions, context, depth, path)?
            } else {
                None
            };
            let formal = read_formal_parameter_items(
                params,
                u32::from(this_param.is_some()),
                span,
                builder,
                options,
                positions,
                context,
                depth,
                path,
                FormalParameterKind::Signature,
            )?;
            let type_parameters = read_ts_type_parameters(
                obj.get_named_property("typeParameters")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeParameters"),
            )?;
            let return_type = read_ts_annotation(
                obj.get_named_property("returnType")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.returnType"),
            )?;
            if kind == "TSCallSignatureDeclaration" {
                Ok(TSSignature::new_ts_call_signature_declaration(
                    span,
                    type_parameters,
                    this_param,
                    formal,
                    return_type,
                    builder,
                ))
            } else if kind == "TSMethodSignature" {
                let method_kind = match read_required_string(&obj, "kind", path)?.as_str() {
                    "method" => TSMethodSignatureKind::Method,
                    "get" => TSMethodSignatureKind::Get,
                    "set" => TSMethodSignatureKind::Set,
                    other => {
                        return Err(napi::Error::from_reason(format!(
                            "{path}.kind: unsupported method kind `{other}`"
                        )));
                    }
                };
                let (key, computed) =
                    read_ts_signature_key(&obj, builder, options, positions, context, depth, path)?;
                Ok(TSSignature::new_ts_method_signature(
                    span,
                    key,
                    computed,
                    obj.get::<bool>("optional")?.unwrap_or(false),
                    method_kind,
                    type_parameters,
                    this_param,
                    formal,
                    return_type,
                    builder,
                ))
            } else {
                Ok(TSSignature::new_ts_construct_signature_declaration(
                    span,
                    type_parameters,
                    formal,
                    return_type,
                    builder,
                ))
            }
        }
        kind => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported signature `{kind}`"
        ))),
    }
}

pub(in crate::convert) fn read_ts_signature_key<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<(PropertyKey<'a>, bool)> {
    let computed = obj.get::<bool>("computed")?.unwrap_or(false);
    let key_value = obj.get_named_property("key")?;
    let key_path = format!("{path}.key");
    let key = if computed {
        PropertyKey::from(read_expression(
            key_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &key_path,
        )?)
    } else {
        read_property_key(
            key_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &key_path,
        )?
    };
    Ok((key, computed))
}
