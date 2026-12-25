#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_module_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let kind = read_required_string(obj, "kind", path)?;
    let declare = obj.get::<bool>("declare")?.unwrap_or(false);
    let id_path = format!("{path}.id");
    let id_value: Unknown<'js> = obj.get_named_property("id")?;
    let id_obj = cast_object(id_value, &id_path)?;
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let is_global = kind == "global";
    let body = if matches!(
        body_value.get_type()?,
        ValueType::Null | ValueType::Undefined
    ) {
        None
    } else {
        let body_path = format!("{path}.body");
        context.enter(body_value, options.max_nodes, &body_path)?;
        let result = (|| {
            let body = cast_object(body_value, &body_path)?;
            if read_required_string(&body, "type", &body_path)? != "TSModuleBlock" {
                return Err(napi::Error::from_reason(format!(
                    "{body_path}.type: expected TSModuleBlock"
                )));
            }
            let statements = body.get_named_property("body")?;
            let statements_path = format!("{body_path}.body");
            let (directives, statements) = read_directives_and_statements(
                statements,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &statements_path,
            )?;
            Ok(TSModuleBlock::new(
                read_span(&body, &body_path, positions)?,
                directives,
                statements,
                builder,
            ))
        })();
        context.leave();
        Some(result?)
    };
    let require_body = || napi::Error::from_reason(format!("{path}.body: expected TSModuleBlock"));
    if is_global {
        if read_required_string(&id_obj, "type", &id_path)? != "Identifier"
            || read_required_string(&id_obj, "name", &id_path)? != "global"
        {
            return Err(napi::Error::from_reason(format!(
                "{id_path}: expected global identifier"
            )));
        }
        return Ok(Statement::new_ts_global_declaration(
            span,
            read_span(&id_obj, &id_path, positions)?,
            body.ok_or_else(require_body)?,
            declare,
            builder,
        ));
    }
    if kind == "module" && read_required_string(&id_obj, "type", &id_path)? == "Literal" {
        if depth + 1 > options.max_depth {
            return Err(napi::Error::from_reason(format!(
                "{id_path}: maximum AST depth exceeded"
            )));
        }
        context.enter(id_value, options.max_nodes, &id_path)?;
        let id = read_string_literal_object(&id_obj, builder, positions, &id_path);
        context.leave();
        let id = id?;
        let attributes_value: Unknown<'js> = obj.get_named_property("attributes")?;
        let attributes = if matches!(
            attributes_value.get_type()?,
            ValueType::Null | ValueType::Undefined
        ) {
            None
        } else {
            read_module_attributes(
                obj, span, id.span, builder, options, positions, context, path,
            )?
        };
        return Ok(Statement::new_ts_external_module_declaration(
            span,
            id,
            attributes,
            body.map(|body| oxc_allocator::Box::new_in(body, builder)),
            declare,
            builder,
        ));
    }
    let kind = match kind.as_str() {
        "module" => TSNamespaceDeclarationKind::Module,
        "namespace" => TSNamespaceDeclarationKind::Namespace,
        _ => {
            return Err(napi::Error::from_reason(format!(
                "{path}.kind: unsupported module kind `{kind}`"
            )));
        }
    };
    let mut body = TSNamespaceDeclarationBody::TSModuleBlock(oxc_allocator::Box::new_in(
        body.ok_or_else(require_body)?,
        builder,
    ));
    let mut names = Vec::new();
    read_ts_namespace_names(
        id_value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &id_path,
        &mut names,
    )?;
    let mut names = names.into_iter();
    let id = names
        .next()
        .ok_or_else(|| napi::Error::from_reason(format!("{id_path}: expected namespace name")))?;
    for name in names.rev() {
        let nested_span = Span::new(name.span.start, span.end);
        body = TSNamespaceDeclarationBody::TSNamespaceDeclaration(TSNamespaceDeclaration::boxed(
            nested_span,
            name,
            body,
            kind,
            false,
            builder,
        ));
    }
    Ok(Statement::new_ts_namespace_declaration(
        span, id, body, kind, declare, builder,
    ))
}

pub(in crate::convert) fn read_ts_namespace_names<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    names: &mut Vec<BindingIdentifier<'a>>,
) -> napi::Result<()> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    let obj = cast_object(value, path)?;
    if read_required_string(&obj, "type", path)? != "TSQualifiedName" {
        names.push(read_binding_identifier(
            value, builder, options, positions, context, depth, path,
        )?);
        return Ok(());
    }
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        read_ts_namespace_names(
            obj.get_named_property("left")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.left"),
            names,
        )?;
        names.push(read_binding_identifier(
            obj.get_named_property("right")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.right"),
        )?);
        Ok(())
    })();
    context.leave();
    result
}
