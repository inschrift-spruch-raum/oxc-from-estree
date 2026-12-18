use std::collections::HashSet;

use napi::{Env, bindgen_prelude::*};
use oxc_allocator::{Allocator, ArenaVec, GetAllocator};
use oxc_ast::{
    ast::{
        AccessorPropertyType, Argument, ArrayExpressionElement, ArrowFunctionBody,
        AssignmentTarget, AssignmentTargetMaybeDefault, AssignmentTargetProperty,
        AssignmentTargetRest, BindingIdentifier, BindingPattern, BindingProperty,
        BindingRestElement, BlockStatement, CatchClause, CatchParameter, ChainElement, Class,
        ClassBody, ClassElement, ClassHeritage, ClassType, Comment, CommentContent, CommentKind,
        CommentNewlines, CommentPosition, Declaration, Decorator, Directive, ExportSpecifier,
        Expression, ForStatementInit, ForStatementLeft, FormalParameter, FormalParameterKind,
        FormalParameterRest, FormalParameters, FunctionBody, FunctionType, Hashbang,
        IdentifierName, IdentifierReference, ImportAttribute, ImportAttributeKey,
        ImportDeclarationSpecifier, ImportOrExportKind, ImportPhase, JSXAttributeItem,
        JSXAttributeName, JSXAttributeValue, JSXChild, JSXClosingElement, JSXClosingFragment,
        JSXElementName, JSXExpression, JSXIdentifier, JSXMemberExpressionObject, JSXOpeningElement,
        JSXOpeningFragment, LabelIdentifier, MemberExpression, MethodDefinitionKind,
        MethodDefinitionType, ModuleDeclaration, ModuleExportName, ObjectPropertyKind, Program,
        PropertyDefinitionType, PropertyKey, PropertyKind, RegExp, RegExpFlags, RegExpPattern,
        SimpleAssignmentTarget, Statement, StringLiteral, SwitchCase, TSAccessibility,
        TSClassImplements, TSEnumBody, TSEnumMember, TSEnumMemberName, TSImportTypeQualifier,
        TSIndexSignatureName, TSInterfaceBody, TSInterfaceDeclaration, TSInterfaceHeritage,
        TSLiteral, TSMappedTypeModifierOperator, TSMethodSignatureKind, TSModuleBlock,
        TSModuleReference, TSNamespaceDeclaration, TSNamespaceDeclarationBody,
        TSNamespaceDeclarationKind, TSSignature, TSThisParameter, TSTupleElement, TSType,
        TSTypeAnnotation, TSTypeName, TSTypeOperatorOperator, TSTypeParameter,
        TSTypeParameterDeclaration, TSTypeParameterInstantiation, TSTypePredicateName,
        TSTypeQueryExprName, TemplateElement, TemplateElementValue, TemplateLiteral,
        VariableDeclarationKind, VariableDeclarator, WithClause, WithClauseKeyword,
    },
    builder::AstBuilder,
};
use oxc_span::{GetSpan, SourceType, Span};
use oxc_str::{Ident, JSStrBuilder, Str};
use oxc_syntax::{
    number::{BigintBase, NumberBase},
    operator::{
        AssignmentOperator, BinaryOperator, LogicalOperator, UnaryOperator, UpdateOperator,
    },
};

/// Language mode and traversal limits for an Oxc 0.156.0 ESTree program.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// The language, JSX, and declaration flags used by the Oxc parser. An unambiguous
    /// module kind takes its value from the object's `sourceType` field.
    pub source_type: SourceType,
    /// Maximum depth of the recursive AST traversal.
    pub max_depth: usize,
    /// Maximum number of visited nodes and maximum length of an input array.
    pub max_nodes: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            source_type: SourceType::unambiguous(),
            max_depth: 512,
            max_nodes: 1_000_000,
        }
    }
}

fn read_required_string<'js>(obj: &Object<'js>, field: &str, path: &str) -> napi::Result<String> {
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

/// Convert the ESTree `Program` object from Oxc 0.156.0 into an arena-allocated Oxc AST.
///
/// The returned AST borrows only from `arena`; JavaScript handles are used during this
/// synchronous call and never escape it.
///
/// Pass `oxc-parser`'s default `parseSync(...).program` object through a synchronous
/// napi-rs callback. Pass `comments` from the same parse result and the original
/// source separately. With no source, the output has empty byte spans and empty
/// source text. Nonempty comments require that original source. The callback can use
/// the returned tree with Oxc semantic analysis or code generation.
///
/// # Example
///
/// ```ignore
/// use napi::{Env, bindgen_prelude::{Array, Object, Result, Utf16String}};
/// use napi_derive::napi;
/// use oxc_allocator::Allocator;
/// use oxc_codegen::Codegen;
/// use oxc_from_estree::{Options, from_estree};
///
/// #[napi]
/// pub fn generate(
///     env: Env,
///     program: Object,
///     comments: Option<Array>,
///     source_text: Option<Utf16String>,
/// ) -> Result<String> {
///     let arena = Allocator::default();
///     let ast = from_estree(&env, program, comments, source_text, &arena, &Options::default())?;
///     Ok(Codegen::new().build(&ast).code)
/// }
/// ```
///
/// # Errors
///
/// Returns a path-specific error for invalid or unsupported input and propagates
/// exceptions raised by JavaScript property access.
pub fn from_estree<'js, 'a>(
    env: &Env, program: Object<'js>, comments: Option<Array<'js>>,
    source_text: Option<Utf16String>, arena: &'a Allocator, options: &Options,
) -> napi::Result<Program<'a>> {
    if options.max_nodes == 0 {
        return Err(napi::Error::from_reason("$: max_nodes must be positive"));
    }
    let source = source_text
        .as_deref()
        .map(String::from_utf16)
        .transpose()
        .map_err(|e| napi::Error::from_reason(format!("$.sourceText: {e}")))?
        .unwrap_or_default();
    if read_required_string(&program, "type", "$")? != "Program" {
        return Err(napi::Error::from_reason("$.type: expected Program"));
    }
    let source = arena.alloc_str(&source);
    let positions = source_text
        .as_ref()
        .map(|_| Positions::new(source))
        .transpose()?;
    let positions = positions.as_ref();
    let root_unknown: Unknown = (&program).into_unknown(env)?;
    let mut context = Context {
        env: env,
        nodes: 1,
        active: vec![root_unknown],
        pure_starts: HashSet::new(),
        no_side_effects_starts: HashSet::new(),
        trivia_candidates: HashSet::new(),
        statement_ends: HashSet::new(),
        operand_ends: HashSet::new(),
        infix_boundaries: Vec::new(),
    };
    let builder = AstBuilder::new(arena);
    let span = read_span(&program, "$", positions)?;
    let source_type = read_source_type(&program, options.source_type)?;
    let (hashbang, hashbang_offsets) = read_hashbang(&program, &builder, positions)?
        .map_or((None, None), |(node, offsets)| (Some(node), Some(offsets)));
    let mut comments = read_comments(
        comments,
        &builder,
        positions,
        source,
        hashbang_offsets,
        options.max_nodes,
        &mut context,
    )?;
    context.pure_starts.extend(
        comments
            .iter()
            .filter(|c| c.content == CommentContent::PureNotApplied)
            .map(|c| c.attached_to),
    );
    context.no_side_effects_starts.extend(
        comments
            .iter()
            .filter(|c| c.content == CommentContent::NoSideEffectsNotApplied)
            .map(|c| c.attached_to),
    );
    let mut previous_comment_end = 0;
    for comment in &comments {
        let start = comment.span.start as usize;
        let gap = &source[previous_comment_end..start];
        let before = gap.trim_end_matches(is_source_space);
        if !before.is_empty() && !gap[before.len()..].contains(is_line_terminator) {
            context
                .trivia_candidates
                .insert((previous_comment_end + before.len()) as u32);
        }
        previous_comment_end = comment.span.end as usize;
    }
    let body_array: Array<'js> = program.get_named_property("body")?;
    let (directives, body) = read_directives_and_statements(
        body_array,
        &builder,
        options,
        positions,
        &mut context,
        0,
        "$.body",
    )?;
    if !context.trivia_candidates.is_empty() {
        attach_trailing_trivia(
            &mut comments,
            source,
            &context.statement_ends,
            &context.operand_ends,
            &mut context.infix_boundaries,
        );
    }
    for comment in &mut comments {
        if comment.content == CommentContent::PureNotApplied
            && !context.pure_starts.contains(&comment.attached_to)
        {
            comment.content = CommentContent::Pure;
        }
        if comment.content == CommentContent::NoSideEffectsNotApplied
            && !context
                .no_side_effects_starts
                .contains(&comment.attached_to)
        {
            comment.content = CommentContent::NoSideEffects;
        }
    }
    Ok(Program::new(
        span,
        source_type,
        source,
        comments,
        hashbang,
        directives,
        body,
        &builder,
    ))
}

fn read_hashbang<'js, 'a>(
    program: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>,
) -> napi::Result<Option<(Hashbang<'a>, (u32, u32))>> {
    let value: Unknown = program.get_named_property("hashbang")?;
    if value.get_type()? == ValueType::Null {
        return Ok(None);
    }
    let path = "$.hashbang";
    let node = cast_object(value, path)?;
    if read_required_string(&node, "type", path)? != "Hashbang" {
        return Err(napi::Error::from_reason(
            "$.hashbang.type: expected Hashbang",
        ));
    }
    let offsets = read_utf16_offsets(&node, path)?;
    let span = byte_span(offsets, path, positions)?;
    let value = read_required_string(&node, "value", path)?;
    if value.contains(is_line_terminator) {
        return Err(napi::Error::from_reason(
            "$.hashbang.value: expected one line",
        ));
    }
    let node = Hashbang::new(span, Str::from_str_in(&value, builder), builder);
    Ok(Some((node, offsets)))
}

fn read_source_type(obj: &Object<'_>, source_type: SourceType) -> napi::Result<SourceType> {
    let value = read_required_string(obj, "sourceType", "$")?;
    let parsed_type = match value.as_str() {
        "script" => source_type.with_script(true),
        "module" => source_type.with_module(true),
        "commonjs" => source_type.with_commonjs(true),
        other => {
            return Err(napi::Error::from_reason(format!(
                "$.sourceType: invalid module kind `{other}`"
            )));
        }
    };
    if !source_type.is_unambiguous() && parsed_type.module_kind() != source_type.module_kind() {
        return Err(napi::Error::from_reason(
            "$.sourceType: conflicts with Options::source_type",
        ));
    }
    Ok(parsed_type)
}

struct Context<'js> {
    env: &'js Env,
    nodes: usize,
    active: Vec<Unknown<'js>>,
    pure_starts: HashSet<u32>,
    no_side_effects_starts: HashSet<u32>,
    trivia_candidates: HashSet<u32>,
    statement_ends: HashSet<u32>,
    operand_ends: HashSet<u32>,
    infix_boundaries: Vec<(u32, u32, &'static str)>,
}

impl<'js> Context<'js> {
    fn record_operand_end(&mut self, span: Span) {
        if !span.is_empty() && self.trivia_candidates.contains(&span.end) {
            self.operand_ends.insert(span.end);
        }
    }

    fn record_infix_boundary(&mut self, left: Span, right: Span, operator: &'static str) {
        if !left.is_empty()
            && !right.is_empty()
            && left.end < right.start
            && self.trivia_candidates.contains(&left.end)
        {
            self.infix_boundaries
                .push((left.end, right.start, operator));
        }
    }

    fn enter(&mut self, value: Unknown<'js>, max_nodes: usize, path: &str) -> napi::Result<()> {
        self.nodes = self
            .nodes
            .checked_add(1)
            .ok_or_else(|| napi::Error::from_reason(format!("{path}: node budget overflow")))?;
        if self.nodes > max_nodes {
            return Err(napi::Error::from_reason(format!(
                "{path}: maximum node budget exceeded"
            )));
        }
        if value.get_type()? != ValueType::Object {
            return Err(napi::Error::from_reason(format!("{path}: expected object")));
        }
        let current: Object<'js> = unsafe { value.cast()? };
        for ancestor in &self.active {
            let ancestor: Object<'js> = unsafe { ancestor.cast()? };
            if self.env.strict_equals(ancestor, current)? {
                return Err(napi::Error::from_reason(format!(
                    "{path}: structural cycle detected"
                )));
            }
        }
        self.active.push(value);
        Ok(())
    }
    fn leave(&mut self) {
        self.active.pop();
    }
    fn consume(&mut self, max_nodes: usize, path: &str) -> napi::Result<()> {
        self.nodes = self
            .nodes
            .checked_add(1)
            .ok_or_else(|| napi::Error::from_reason(format!("{path}: node budget overflow")))?;
        if self.nodes > max_nodes {
            return Err(napi::Error::from_reason(format!(
                "{path}: maximum node budget exceeded"
            )));
        }
        Ok(())
    }
}

struct Positions<'source> {
    utf16_to_utf8: Vec<Option<u32>>,
    source: &'source str,
}

impl<'source> Positions<'source> {
    fn new(source: &'source str) -> napi::Result<Self> {
        if u32::try_from(source.len()).is_err() {
            return Err(napi::Error::from_reason("$.sourceText: source too long"));
        }
        let mut offsets = vec![Some(0)];
        for (byte, ch) in source.char_indices() {
            if ch.len_utf16() == 2 {
                offsets.push(None);
            }
            offsets.push(u32::try_from(byte + ch.len_utf8()).ok());
        }
        Ok(Self {
            utf16_to_utf8: offsets,
            source,
        })
    }

    fn byte(&self, offset: u32, path: &str) -> napi::Result<u32> {
        self.utf16_to_utf8
            .get(offset as usize)
            .copied()
            .flatten()
            .ok_or_else(|| {
                napi::Error::from_reason(format!(
                    "{path}: UTF-16 offset {offset} is out of bounds or splits a surrogate pair"
                ))
            })
    }
}

fn read_span(obj: &Object<'_>, path: &str, positions: Option<&Positions>) -> napi::Result<Span> {
    let offsets = read_utf16_offsets(obj, path)?;
    byte_span(offsets, path, positions)
}

fn read_utf16_offsets(obj: &Object<'_>, path: &str) -> napi::Result<(u32, u32)> {
    let start = checked_offset(obj.get_named_property("start")?, &format!("{path}.start"))?;
    let end = checked_offset(obj.get_named_property("end")?, &format!("{path}.end"))?;
    if start > end {
        return Err(napi::Error::from_reason(format!(
            "{path}: start is after end"
        )));
    }
    let range: Unknown = obj.get_named_property("range")?;
    if range.get_type()? != ValueType::Undefined {
        let range_path = format!("{path}.range");
        // SAFETY: `Array::from_napi_value` checks the value with Node-API before using its length.
        let range: Array = unsafe { range.cast() }
            .map_err(|_| napi::Error::from_reason(format!("{range_path}: expected array")))?;
        if range.len() != 2 {
            return Err(napi::Error::from_reason(format!(
                "{range_path}: expected two offsets"
            )));
        }
        for (index, expected) in [(0, start), (1, end)] {
            let offset_path = format!("{range_path}[{index}]");
            let value = range.get(index)?.ok_or_else(|| {
                napi::Error::from_reason(format!("{offset_path}: missing offset"))
            })?;
            if checked_offset(value, &offset_path)? != expected {
                return Err(napi::Error::from_reason(format!(
                    "{range_path}: conflicts with start/end"
                )));
            }
        }
    }
    Ok((start, end))
}

fn byte_span(
    (start, end): (u32, u32), path: &str, positions: Option<&Positions>,
) -> napi::Result<Span> {
    match positions {
        Some(map) => Ok(Span::new(
            map.byte(start, &format!("{path}.start"))?,
            map.byte(end, &format!("{path}.end"))?,
        )),
        None => Ok(Span::empty(0)),
    }
}

fn checked_offset(value: Unknown<'_>, path: &str) -> napi::Result<u32> {
    match value.get_type()? {
        ValueType::Undefined => Err(napi::Error::from_reason(format!(
            "{path}: missing required offset"
        ))),
        ValueType::Number => {
            // SAFETY: the value has been checked to be a JavaScript number.
            let number: f64 = unsafe { value.cast()? };
            if number >= 0.0 && number <= f64::from(u32::MAX) && number.fract() == 0.0 {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                return Ok(number as u32);
            }
            Err(napi::Error::from_reason(format!(
                "{path}: expected a nonnegative u32 integer"
            )))
        }
        actual => Err(napi::Error::from_reason(format!(
            "{path}: expected a number, got {actual}"
        ))),
    }
}

fn read_directives_and_statements<'js, 'a>(
    array: Array<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<(ArenaVec<'a, Directive<'a>>, ArenaVec<'a, Statement<'a>>)> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    if usize::try_from(array.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: array exceeds node budget"
        )));
    }
    let mut directives = ArenaVec::new_in(builder);
    let mut statements = ArenaVec::new_in(builder);
    let mut directive_prologue = true;
    for index in 0..array.len() {
        let item_path = format!("{path}[{index}]");
        if !array.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing statement")))?;
        let statement = read_statement(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?;
        let directive = if directive_prologue {
            directive_from_statement(value, &statement, builder, &item_path)?
        } else {
            None
        };
        if let Some(directive) = directive {
            directives.push(directive);
        } else {
            directive_prologue = false;
            statements.push(statement);
        }
    }
    Ok((directives, statements))
}

fn directive_from_statement<'js, 'a>(
    input: Unknown<'js>, statement: &Statement<'a>, builder: &AstBuilder<'a>, path: &str,
) -> napi::Result<Option<Directive<'a>>> {
    let Statement::ExpressionStatement(statement) = statement else {
        return Ok(None);
    };
    let object = cast_object(input, path)?;
    let marker: Unknown = object.get_named_property("directive")?;
    let marker: Utf16String = match marker.get_type()? {
        ValueType::Null | ValueType::Undefined => return Ok(None),
        ValueType::String => {
            // SAFETY: the directive marker has just been checked as a JavaScript string.
            unsafe { marker.cast()? }
        }
        actual => {
            return Err(napi::Error::from_reason(format!(
                "{path}.directive: expected string, got {actual}"
            )));
        }
    };
    let marker = String::from_utf16(&marker)
        .map_err(|error| napi::Error::from_reason(format!("{path}.directive: {error}")))?;
    let Expression::StringLiteral(literal) = &statement.expression else {
        return Err(napi::Error::from_reason(format!(
            "{path}.directive: expected a string literal"
        )));
    };
    let raw_content = literal.raw.and_then(|raw| {
        let raw = raw.as_str();
        raw.get(1..raw.len().saturating_sub(1))
    });
    if raw_content != Some(marker.as_str()) {
        return Err(napi::Error::from_reason(format!(
            "{path}.directive: conflicts with expression.raw"
        )));
    }
    Ok(Some(Directive::new(
        statement.span,
        literal.as_ref().clone(),
        Str::from_str_in(&marker, builder),
        builder,
    )))
}

fn read_statement_array<'js, 'a>(
    array: Array<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, Statement<'a>>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    if usize::try_from(array.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: array exceeds node budget"
        )));
    }
    let mut out = ArenaVec::new_in(builder);
    for index in 0..array.len() {
        if !array.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{path}[{index}]: sparse array hole"
            )));
        }
        let value: Unknown<'js> = array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{path}[{index}]: missing element")))?;
        out.push(read_statement(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}[{index}]"),
        )?);
    }
    Ok(out)
}

fn read_statement<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = read_statement_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    let mut statement = result?;
    let span = statement.span();
    if !span.is_empty() && context.trivia_candidates.contains(&span.end) {
        context.statement_ends.insert(span.end);
    }
    let start = span.start;
    if context.no_side_effects_starts.contains(&start) && mark_function_statement(&mut statement) {
        context.no_side_effects_starts.remove(&start);
    }
    Ok(statement)
}

fn mark_function_expression(expr: &mut Expression<'_>) -> bool {
    match expr {
        Expression::FunctionExpression(f) => f.pure = true,
        Expression::ArrowFunctionExpression(f) => f.pure = true,
        _ => return false,
    }
    true
}

fn mark_function_statement(statement: &mut Statement<'_>) -> bool {
    use oxc_ast::ast::ExportDefaultDeclarationKind as DefaultKind;
    let variable = match statement {
        Statement::FunctionDeclaration(f) => {
            f.pure = true;
            return true;
        }
        Statement::ExportDefaultDeclaration(export) => {
            match &mut export.declaration {
                DefaultKind::FunctionDeclaration(f) | DefaultKind::FunctionExpression(f) => {
                    f.pure = true
                }
                DefaultKind::ArrowFunctionExpression(f) => f.pure = true,
                _ => return false,
            }
            return true;
        }
        Statement::ExportDeclaration(export) => match &mut export.declaration {
            Declaration::FunctionDeclaration(f) => {
                f.pure = true;
                return true;
            }
            Declaration::VariableDeclaration(var) => var,
            _ => return false,
        },
        Statement::VariableDeclaration(var) => var,
        _ => return false,
    };
    variable.kind.is_const()
        && variable
            .declarations
            .first_mut()
            .and_then(|decl| decl.init.as_mut())
            .is_some_and(mark_function_expression)
}

fn read_statement_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let obj: Object<'js> = cast_object(value, path)?;
    let kind = read_required_string(&obj, "type", path)?;
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    let span = read_span(&obj, path, positions)?;
    match kind.as_str() {
        "EmptyStatement" => Ok(read_empty_statement(span, builder)),
        "ExpressionStatement" => read_expression_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "BlockStatement" => read_block_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ReturnStatement" => read_return_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ThrowStatement" => read_throw_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "IfStatement" => read_if_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "VariableDeclaration" => {
            let (span, kind, declarations) = read_variable_declaration_object(
                &obj, builder, options, positions, context, depth, path,
            )?;
            Ok(Statement::new_variable_declaration(
                span,
                kind,
                declarations,
                obj.get::<bool>("declare")?.unwrap_or(false),
                builder,
            ))
        }
        "FunctionDeclaration" => read_function_declaration(
            &obj, span, builder, options, positions, context, depth, path, false,
        ),
        "TSDeclareFunction" => {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            let params = read_formal_parameters(
                &obj,
                builder,
                options,
                positions,
                context,
                depth,
                path,
                FormalParameterKind::FormalParameter,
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
            let return_value: Unknown<'js> = obj.get_named_property("returnType")?;
            let return_type = if matches!(
                return_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                let annotation_obj = cast_object(return_value, &format!("{path}.returnType"))?;
                let annotation_path = format!("{path}.returnType");
                let annotation_span = read_span(&annotation_obj, &annotation_path, positions)?;
                let annotation = read_ts_type(
                    annotation_obj.get_named_property("typeAnnotation")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{annotation_path}.typeAnnotation"),
                )?;
                Some(TSTypeAnnotation::boxed(
                    annotation_span,
                    annotation,
                    builder,
                ))
            };
            Ok(Statement::new_function_declaration(
                span,
                FunctionType::TSDeclareFunction,
                Some(id),
                obj.get::<bool>("generator")?.unwrap_or(false),
                obj.get::<bool>("async")?.unwrap_or(false),
                obj.get::<bool>("declare")?.unwrap_or(false),
                type_parameters,
                None,
                params,
                return_type,
                None,
                builder,
            ))
        }
        "ClassDeclaration" => read_class_declaration(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSImportEqualsDeclaration" => {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            let module_reference = read_ts_module_reference(
                obj.get_named_property("moduleReference")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.moduleReference"),
            )?;
            let import_kind = read_import_export_kind(&obj, "importKind", path)?;
            Ok(Statement::new_ts_import_equals_declaration(
                span,
                id,
                module_reference,
                import_kind,
                builder,
            ))
        }
        "TSExportAssignment" => {
            let expression = read_child_expression(
                &obj,
                "expression",
                builder,
                options,
                positions,
                context,
                depth,
                path,
            )?;
            Ok(Statement::new_ts_export_assignment(
                span, expression, builder,
            ))
        }
        "TSNamespaceExportDeclaration" => {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            Ok(Statement::new_ts_namespace_export_declaration(
                span,
                IdentifierName::new(id.span, id.name, builder),
                builder,
            ))
        }
        "TSModuleDeclaration" => read_ts_module_declaration(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSEnumDeclaration" => {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            let body_path = format!("{path}.body");
            let body = cast_object(obj.get_named_property("body")?, &body_path)?;
            if read_required_string(&body, "type", &body_path)? != "TSEnumBody" {
                return Err(napi::Error::from_reason(format!(
                    "{body_path}.type: expected TSEnumBody"
                )));
            }
            let items: Array<'js> = body.get_named_property("members")?;
            if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
                return Err(napi::Error::from_reason(format!(
                    "{body_path}.members: array exceeds node budget"
                )));
            }
            let mut members = ArenaVec::new_in(builder);
            for index in 0..items.len() {
                let item_path = format!("{body_path}.members[{index}]");
                if !items.has_element(index)? {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}: sparse array hole"
                    )));
                }
                let item = items.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing enum member"))
                })?;
                context.enter(item, options.max_nodes, &item_path)?;
                let result = read_ts_enum_member(
                    item,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                );
                context.leave();
                members.push(result?);
            }
            let body = TSEnumBody::new(read_span(&body, &body_path, positions)?, members, builder);
            Ok(Statement::new_ts_enum_declaration(
                span,
                id,
                body,
                obj.get::<bool>("const")?.unwrap_or(false),
                obj.get::<bool>("declare")?.unwrap_or(false),
                builder,
            ))
        }
        "TSTypeAliasDeclaration" => {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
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
            let type_annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            let declare = obj.get::<bool>("declare")?.unwrap_or(false);
            Ok(Statement::new_ts_type_alias_declaration(
                span,
                id,
                type_parameters,
                type_annotation,
                declare,
                builder,
            ))
        }
        "TSInterfaceDeclaration" => read_ts_interface_declaration(
            &obj, span, builder, options, positions, context, depth, path,
        )
        .map(Statement::TSInterfaceDeclaration),
        "WhileStatement" => read_while_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "DoWhileStatement" => read_do_while_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ForStatement" => read_for_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ForInStatement" => read_for_in_statement(
            &obj, span, builder, options, positions, context, depth, path, false,
        ),
        "ForOfStatement" => read_for_in_statement(
            &obj, span, builder, options, positions, context, depth, path, true,
        ),
        "TryStatement" => read_try_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "SwitchStatement" => read_switch_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "LabeledStatement" => read_labeled_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "WithStatement" => read_with_statement(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ImportDeclaration" => read_import_declaration(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ExportAllDeclaration" => read_export_all_declaration(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ExportNamedDeclaration" => read_export_named_declaration(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ExportDefaultDeclaration" => read_export_default_declaration(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "DebuggerStatement" => Ok(read_debugger_statement(span, builder)),
        "BreakStatement" => read_break_statement(&obj, span, builder, positions, path),
        "ContinueStatement" => read_continue_statement(&obj, span, builder, positions, path),
        other => Err(napi::Error::from_reason(format!(
            "{path}: unsupported statement type `{other}`"
        ))),
    }
}

fn read_module_source<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<StringLiteral<'a>> {
    let value: Unknown<'js> = obj.get_named_property("source")?;
    let path = format!("{path}.source");
    let source = cast_object(value, &path)?;
    read_string_literal(&source, builder, positions, &path)
}

fn read_string_literal<'js, 'a>(
    source: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<StringLiteral<'a>> {
    if read_required_string(source, "type", path)? != "Literal" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected Literal"
        )));
    }
    read_string_literal_object(source, builder, positions, path)
}

fn read_string_literal_object<'js, 'a>(
    source: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<StringLiteral<'a>> {
    let span = read_span(source, path, positions)?;
    let value: Unknown<'js> = source.get_named_property("value")?;
    if value.get_type()? != ValueType::String {
        return Err(napi::Error::from_reason(format!(
            "{path}.value: expected string"
        )));
    }
    let text: Utf16String = unsafe { value.cast()? };
    let mut js = JSStrBuilder::new_in(builder);
    js.push_utf16(&text);
    Ok(StringLiteral::new(
        span,
        js.into_js_str(),
        read_string_raw(source, span, &text, builder, positions, path)?,
        builder,
    ))
}

fn read_module_export_name<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
    as_reference: bool,
) -> napi::Result<ModuleExportName<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    match read_required_string(&obj, "type", path)?.as_str() {
        "Identifier" => {
            let name = read_required_string(&obj, "name", path)?;
            let ident = builder.allocator().alloc_str(&name);
            if as_reference {
                Ok(ModuleExportName::IdentifierReference(
                    IdentifierReference::new(span, ident, builder),
                ))
            } else {
                Ok(ModuleExportName::IdentifierName(IdentifierName::new(
                    span, ident, builder,
                )))
            }
        }
        "Literal" if !as_reference => {
            let text: Utf16String = obj.get_named_property("value")?;
            let mut js = JSStrBuilder::new_in(builder);
            js.push_utf16(&text);
            Ok(ModuleExportName::StringLiteral(StringLiteral::new(
                span,
                js.into_js_str(),
                read_string_raw(&obj, span, &text, builder, positions, path)?,
                builder,
            )))
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported module export name `{other}`"
        ))),
    }
}

fn read_import_export_kind(
    obj: &Object<'_>, field: &str, path: &str,
) -> napi::Result<ImportOrExportKind> {
    match obj.get::<String>(field)?.as_deref() {
        None | Some("value") => Ok(ImportOrExportKind::Value),
        Some("type") => Ok(ImportOrExportKind::Type),
        Some(kind) => Err(napi::Error::from_reason(format!(
            "{path}.{field}: unsupported module kind `{kind}`"
        ))),
    }
}

fn module_attribute_trivia(mut text: &str) -> &str {
    loop {
        text = text.trim_start_matches(is_source_space);
        if let Some(comment) = text.strip_prefix("/*") {
            let Some((_, after)) = comment.split_once("*/") else {
                return "";
            };
            text = after;
        } else if let Some(comment) = text.strip_prefix("//") {
            let Some(end) = comment.find(['\n', '\r', '\u{2028}', '\u{2029}']) else {
                return "";
            };
            text = &comment[end..];
        } else {
            return text;
        }
    }
}

fn read_module_attributes<'js, 'a>(
    obj: &Object<'js>, span: Span, source_span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, path: &str,
) -> napi::Result<Option<oxc_allocator::Box<'a, WithClause<'a>>>> {
    let items: Array = obj.get_named_property("attributes")?;
    let mut entries = ArenaVec::new_in(builder);
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.attributes: array exceeds node budget"
        )));
    }
    for index in 0..items.len() {
        let item_path = format!("{path}.attributes[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value = items.get(index)?.ok_or_else(|| {
            napi::Error::from_reason(format!("{item_path}: missing import attribute"))
        })?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result = (|| {
            let item = cast_object(value, &item_path)?;
            if read_required_string(&item, "type", &item_path)? != "ImportAttribute" {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: expected ImportAttribute"
                )));
            }
            let key_path = format!("{item_path}.key");
            let key = cast_object(item.get_named_property("key")?, &key_path)?;
            let key = match read_required_string(&key, "type", &key_path)?.as_str() {
                "Identifier" => ImportAttributeKey::new_identifier(
                    read_span(&key, &key_path, positions)?,
                    Ident::from_str_in(&read_required_string(&key, "name", &key_path)?, builder),
                    builder,
                ),
                "Literal" => ImportAttributeKey::StringLiteral(read_string_literal(
                    &key, builder, positions, &key_path,
                )?),
                _ => {
                    return Err(napi::Error::from_reason(format!(
                        "{key_path}: expected identifier or string literal"
                    )));
                }
            };
            let value_path = format!("{item_path}.value");
            let value = cast_object(item.get_named_property("value")?, &value_path)?;
            let value = read_string_literal(&value, builder, positions, &value_path)?;
            Ok(ImportAttribute::new(
                read_span(&item, &item_path, positions)?,
                key,
                value,
                builder,
            ))
        })();
        context.leave();
        entries.push(result?);
    }
    let clause = positions.and_then(|positions| {
        let start = source_span.end as usize;
        let end = span.end as usize;
        let suffix = positions.source.get(start..end)?;
        let keyword_text = module_attribute_trivia(suffix);
        let (keyword, after) = if let Some(after) = keyword_text.strip_prefix("with") {
            (WithClauseKeyword::With, after)
        } else {
            (
                WithClauseKeyword::Assert,
                keyword_text.strip_prefix("assert")?,
            )
        };
        let opening = module_attribute_trivia(after);
        let after_open = opening.strip_prefix('{')?;
        let tail = if let Some(last) = entries.last() {
            let entry_end = last.span.end as usize;
            if entry_end < end - after_open.len() {
                return None;
            }
            positions.source.get(entry_end..end)?
        } else {
            after_open
        };
        let tail = module_attribute_trivia(tail);
        let close = module_attribute_trivia(tail.strip_prefix(',').unwrap_or(tail));
        if !close.starts_with('}') {
            return None;
        }
        Some((
            Span::new((end - opening.len()) as u32, (end - close.len() + 1) as u32),
            keyword,
        ))
    });
    let clause = clause.or_else(|| {
        Some((
            Span::new(entries.first()?.span.start, entries.last()?.span.end),
            WithClauseKeyword::With,
        ))
    });
    Ok(clause.map(|(span, keyword)| WithClause::boxed(span, keyword, entries, builder)))
}

fn read_import_phase(obj: &Object<'_>, path: &str) -> napi::Result<Option<ImportPhase>> {
    let value: Unknown = obj.get_named_property("phase")?;
    match value.get_type()? {
        ValueType::Null => Ok(None),
        ValueType::String => {
            // SAFETY: the Node-API value has been checked as a string.
            let phase: String = unsafe { value.cast()? };
            match phase.as_str() {
                "source" => Ok(Some(ImportPhase::Source)),
                "defer" => Ok(Some(ImportPhase::Defer)),
                _ => Err(napi::Error::from_reason(format!(
                    "{path}.phase: unsupported import phase `{phase}`"
                ))),
            }
        }
        _ => Err(napi::Error::from_reason(format!(
            "{path}.phase: expected string or null"
        ))),
    }
}

fn read_import_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let items: Array<'js> = obj.get_named_property("specifiers")?;
    let mut specifiers = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.specifiers[{index}]");
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing specifier")))?;
        let item = cast_object(value, &item_path)?;
        let kind = read_required_string(&item, "type", &item_path)?;
        let item_span = read_span(&item, &item_path, positions)?;
        let specifier = match kind.as_str() {
            "ImportDefaultSpecifier" => {
                let local = read_binding_identifier(
                    item.get_named_property("local")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.local"),
                )?;
                ImportDeclarationSpecifier::new_import_default_specifier(item_span, local, builder)
            }
            "ImportNamespaceSpecifier" => {
                let local = read_binding_identifier(
                    item.get_named_property("local")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.local"),
                )?;
                ImportDeclarationSpecifier::new_import_namespace_specifier(
                    item_span, local, builder,
                )
            }
            "ImportSpecifier" => {
                let imported = read_module_export_name(
                    item.get_named_property("imported")?,
                    builder,
                    positions,
                    &format!("{item_path}.imported"),
                    false,
                )?;
                let local = read_binding_identifier(
                    item.get_named_property("local")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.local"),
                )?;
                ImportDeclarationSpecifier::new_import_specifier(
                    item_span,
                    imported,
                    local,
                    read_import_export_kind(&item, "importKind", &item_path)?,
                    builder,
                )
            }
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: unsupported import specifier `{other}`"
                )));
            }
        };
        specifiers.push(specifier);
    }
    let source = read_module_source(obj, builder, positions, path)?;
    let attributes = read_module_attributes(
        obj,
        span,
        source.span,
        builder,
        options,
        positions,
        context,
        path,
    )?;
    // Oxc serializes both side-effect imports and empty named imports as `specifiers: []`.
    let has_empty_named_import = positions
        .and_then(|positions| {
            positions
                .source
                .get(span.start as usize..source.span.start as usize)
        })
        .and_then(|prefix| prefix.strip_prefix("import"))
        .is_some_and(|prefix| module_attribute_trivia(prefix).starts_with('{'));
    let specifiers = (!specifiers.is_empty() || has_empty_named_import).then_some(specifiers);
    Ok(Statement::from(ModuleDeclaration::new_import_declaration(
        span,
        specifiers,
        source,
        read_import_phase(obj, path)?,
        attributes,
        read_import_export_kind(obj, "importKind", path)?,
        builder,
    )))
}

fn read_export_specifiers<'js, 'a>(
    items: Array<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
    local_reference: bool,
) -> napi::Result<ArenaVec<'a, ExportSpecifier<'a>>> {
    let mut out = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}[{index}]");
        let value: Unknown<'js> = items.get(index)?.ok_or_else(|| {
            napi::Error::from_reason(format!("{item_path}: missing export specifier"))
        })?;
        let item = cast_object(value, &item_path)?;
        if read_required_string(&item, "type", &item_path)? != "ExportSpecifier" {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.type: expected ExportSpecifier"
            )));
        }
        let span = read_span(&item, &item_path, positions)?;
        let local = read_module_export_name(
            item.get_named_property("local")?,
            builder,
            positions,
            &format!("{item_path}.local"),
            local_reference,
        )?;
        let exported = read_module_export_name(
            item.get_named_property("exported")?,
            builder,
            positions,
            &format!("{item_path}.exported"),
            false,
        )?;
        out.push(ExportSpecifier::new(
            span,
            local,
            exported,
            read_import_export_kind(&item, "exportKind", &item_path)?,
            builder,
        ));
    }
    Ok(out)
}

fn read_export_all_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, _depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let source = read_module_source(obj, builder, positions, path)?;
    let attributes = read_module_attributes(
        obj,
        span,
        source.span,
        builder,
        options,
        positions,
        context,
        path,
    )?;
    let exported_value: Unknown<'js> = obj.get_named_property("exported")?;
    let exported = match exported_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_module_export_name(
            exported_value,
            builder,
            positions,
            &format!("{path}.exported"),
            false,
        )?),
    };
    Ok(Statement::from(
        ModuleDeclaration::new_export_all_declaration(
            span,
            exported,
            source,
            attributes,
            read_import_export_kind(obj, "exportKind", path)?,
            builder,
        ),
    ))
}

fn read_ts_interface_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, TSInterfaceDeclaration<'a>>> {
    let id = read_binding_identifier(
        obj.get_named_property("id")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.id"),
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
    let extends: Array<'js> = obj.get_named_property("extends")?;
    let mut heritage = ArenaVec::new_in(builder);
    for index in 0..extends.len() {
        let heritage_path = format!("{path}.extends[{index}]");
        let heritage_value = extends.get(index)?.ok_or_else(|| {
            napi::Error::from_reason(format!("{heritage_path}: missing heritage"))
        })?;
        let heritage_obj = cast_object(heritage_value, &heritage_path)?;
        let heritage_span = read_span(&heritage_obj, &heritage_path, positions)?;
        if read_required_string(&heritage_obj, "type", &heritage_path)? != "TSInterfaceHeritage" {
            return Err(napi::Error::from_reason(format!(
                "{heritage_path}.type: expected TSInterfaceHeritage"
            )));
        }
        let type_name = read_ts_type_name(
            heritage_obj.get_named_property("expression")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{heritage_path}.expression"),
        )?;
        let type_arguments = read_type_arguments(
            &heritage_obj,
            "typeArguments",
            builder,
            options,
            positions,
            context,
            depth + 1,
            &heritage_path,
        )?;
        heritage.push(TSInterfaceHeritage::new(
            heritage_span,
            type_name,
            type_arguments,
            builder,
        ));
    }
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let body_obj = cast_object(body_value, &format!("{path}.body"))?;
    let body_path = format!("{path}.body");
    let body_span = read_span(&body_obj, &body_path, positions)?;
    if read_required_string(&body_obj, "type", &body_path)? != "TSInterfaceBody" {
        return Err(napi::Error::from_reason(format!(
            "{body_path}.type: expected TSInterfaceBody"
        )));
    }
    let signatures = read_ts_members(
        body_obj.get_named_property("body")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{body_path}.body"),
    )?;
    let body = TSInterfaceBody::boxed(body_span, signatures, builder);
    let declare = obj.get::<bool>("declare")?.unwrap_or(false);
    Ok(TSInterfaceDeclaration::boxed(
        span,
        id,
        type_parameters,
        heritage,
        body,
        declare,
        builder,
    ))
}

fn read_export_default_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    use oxc_ast::ast::ExportDefaultDeclarationKind;

    let declaration: Unknown<'js> = obj.get_named_property("declaration")?;
    let declaration_path = format!("{path}.declaration");
    let depth = depth + 1;
    context.enter(declaration, options.max_nodes, &declaration_path)?;
    let converted = (|| {
        let object = cast_object(declaration, &declaration_path)?;
        let kind = read_required_string(&object, "type", &declaration_path)?;
        match kind.as_str() {
            "FunctionDeclaration" | "ClassDeclaration" => {
                if depth > options.max_depth {
                    return Err(napi::Error::from_reason(format!(
                        "{declaration_path}: maximum AST depth exceeded"
                    )));
                }
                let inner_span = read_span(&object, &declaration_path, positions)?;
                if kind == "FunctionDeclaration" {
                    let Statement::FunctionDeclaration(function) = read_function_declaration(
                        &object,
                        inner_span,
                        builder,
                        options,
                        positions,
                        context,
                        depth,
                        &declaration_path,
                        true,
                    )?
                    else {
                        unreachable!("function declaration reader returned another kind");
                    };
                    Ok(ExportDefaultDeclarationKind::FunctionDeclaration(function))
                } else {
                    read_class(
                        &object,
                        inner_span,
                        ClassType::ClassDeclaration,
                        builder,
                        options,
                        positions,
                        context,
                        depth,
                        &declaration_path,
                    )
                    .map(ExportDefaultDeclarationKind::ClassDeclaration)
                }
            }
            "TSInterfaceDeclaration" => {
                if depth > options.max_depth {
                    return Err(napi::Error::from_reason(format!(
                        "{declaration_path}: maximum AST depth exceeded"
                    )));
                }
                let inner_span = read_span(&object, &declaration_path, positions)?;
                read_ts_interface_declaration(
                    &object,
                    inner_span,
                    builder,
                    options,
                    positions,
                    context,
                    depth,
                    &declaration_path,
                )
                .map(ExportDefaultDeclarationKind::TSInterfaceDeclaration)
            }
            _ => read_expression_object(
                &object,
                &kind,
                builder,
                options,
                positions,
                context,
                depth,
                &declaration_path,
            )
            .map(Into::into),
        }
    })();
    context.leave();
    Ok(Statement::from(
        ModuleDeclaration::new_export_default_declaration(span, converted?, builder),
    ))
}

fn read_ts_module_reference<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSModuleReference<'a>> {
    let obj = cast_object(value, path)?;
    if read_required_string(&obj, "type", path)? == "TSExternalModuleReference" {
        context.enter(value, options.max_nodes, path)?;
        let result = (|| {
            let expression_path = format!("{path}.expression");
            let Expression::StringLiteral(expression) = read_expression(
                obj.get_named_property("expression")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &expression_path,
            )?
            else {
                return Err(napi::Error::from_reason(format!(
                    "{expression_path}: expected string literal"
                )));
            };
            Ok(TSModuleReference::new_external_module_reference(
                read_span(&obj, path, positions)?,
                expression.unbox(),
                builder,
            ))
        })();
        context.leave();
        return result;
    }
    match read_ts_type_name(value, builder, options, positions, context, depth, path)? {
        TSTypeName::IdentifierReference(id) => Ok(TSModuleReference::IdentifierReference(id)),
        TSTypeName::QualifiedName(name) => Ok(TSModuleReference::QualifiedName(name)),
        _ => Err(napi::Error::from_reason(format!(
            "{path}: expected module reference"
        ))),
    }
}

fn read_ts_module_declaration<'js, 'a>(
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
        return Ok(Statement::new_ts_external_module_declaration(
            span,
            id?,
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

fn read_ts_namespace_names<'js, 'a>(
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

fn read_ts_enum_member<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSEnumMember<'a>> {
    let member = cast_object(value, path)?;
    if read_required_string(&member, "type", path)? != "TSEnumMember" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected TSEnumMember"
        )));
    }
    let id_path = format!("{path}.id");
    let id_value: Unknown<'js> = member.get_named_property("id")?;
    let computed = member.get::<bool>("computed")?.unwrap_or(false);
    context.enter(id_value, options.max_nodes, &id_path)?;
    let result = (|| {
        let id_obj = cast_object(id_value, &id_path)?;
        let kind = read_required_string(&id_obj, "type", &id_path)?;
        if !computed && kind == "Identifier" {
            let name = read_required_string(&id_obj, "name", &id_path)?;
            return Ok(TSEnumMemberName::new_identifier(
                read_span(&id_obj, &id_path, positions)?,
                Ident::from_str_in(&name, builder),
                builder,
            ));
        }
        match read_expression_object(
            &id_obj,
            &kind,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &id_path,
        )? {
            Expression::StringLiteral(node) if computed => {
                Ok(TSEnumMemberName::ComputedString(node))
            }
            Expression::StringLiteral(node) => Ok(TSEnumMemberName::String(node)),
            Expression::TemplateLiteral(node) if computed && node.expressions.is_empty() => {
                Ok(TSEnumMemberName::ComputedTemplateString(node))
            }
            _ => Err(napi::Error::from_reason(format!(
                "{id_path}: expected an identifier, string, or computed string without substitutions"
            ))),
        }
    })();
    context.leave();
    let id = result?;
    let value: Unknown<'js> = member.get_named_property("initializer")?;
    let initializer = if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        None
    } else {
        Some(read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.initializer"),
        )?)
    };
    Ok(TSEnumMember::new(
        read_span(&member, path, positions)?,
        id,
        initializer,
        builder,
    ))
}

fn read_export_named_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let declaration_value: Unknown<'js> = obj.get_named_property("declaration")?;
    if !matches!(
        declaration_value.get_type()?,
        ValueType::Null | ValueType::Undefined
    ) {
        let declaration_statement = read_statement(
            declaration_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.declaration"),
        )?;
        let declaration = Declaration::try_from(declaration_statement).map_err(|_| {
            napi::Error::from_reason(format!(
                "{path}.declaration: expected a declaration statement"
            ))
        })?;
        return Ok(Statement::from(ModuleDeclaration::new_export_declaration(
            span,
            declaration,
            builder,
        )));
    }
    let specifiers: Array<'js> = obj.get_named_property("specifiers")?;
    let source_value: Unknown<'js> = obj.get_named_property("source")?;
    let local_reference = matches!(
        source_value.get_type()?,
        ValueType::Null | ValueType::Undefined
    );
    let converted = read_export_specifiers(
        specifiers,
        builder,
        positions,
        &format!("{path}.specifiers"),
        local_reference,
    )?;
    if !local_reference {
        let source_path = format!("{path}.source");
        let source_obj = cast_object(source_value, &source_path)?;
        let source = read_string_literal(&source_obj, builder, positions, &source_path)?;
        let attributes = read_module_attributes(
            obj,
            span,
            source.span,
            builder,
            options,
            positions,
            context,
            path,
        )?;
        return Ok(Statement::from(
            ModuleDeclaration::new_export_from_declaration(
                span,
                converted,
                source,
                read_import_export_kind(obj, "exportKind", path)?,
                attributes,
                builder,
            ),
        ));
    }
    Ok(Statement::from(
        ModuleDeclaration::new_export_named_declaration(
            span,
            converted,
            read_import_export_kind(obj, "exportKind", path)?,
            builder,
        ),
    ))
}

fn read_jsx_identifier<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<JSXIdentifier<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    if read_required_string(&obj, "type", path)? != "JSXIdentifier" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected JSXIdentifier"
        )));
    }
    let name = read_required_string(&obj, "name", path)?;
    Ok(JSXIdentifier::new(
        span,
        Str::from_str_in(&name, builder),
        builder,
    ))
}

fn read_jsx_member_object<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<JSXMemberExpressionObject<'a>> {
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
            "JSXIdentifier" => {
                let name = read_required_string(&obj, "name", path)?;
                if name == "this" {
                    return Ok(JSXMemberExpressionObject::new_this_expression(
                        span, builder,
                    ));
                }
                Ok(JSXMemberExpressionObject::new_identifier_reference(
                    span,
                    Ident::from_str_in(&name, builder),
                    builder,
                ))
            }
            "JSXMemberExpression" => {
                let object = read_jsx_member_object(
                    obj.get_named_property("object")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.object"),
                )?;
                let property = read_jsx_identifier(
                    obj.get_named_property("property")?,
                    builder,
                    positions,
                    &format!("{path}.property"),
                )?;
                Ok(JSXMemberExpressionObject::new_member_expression(
                    span, object, property, builder,
                ))
            }
            other => Err(napi::Error::from_reason(format!(
                "{path}.type: unsupported JSX member object `{other}`"
            ))),
        }
    })();
    context.leave();
    result
}

fn read_jsx_name<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<JSXElementName<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    match read_required_string(&obj, "type", path)?.as_str() {
        "JSXIdentifier" => {
            let name = read_required_string(&obj, "name", path)?;
            // Oxc serializes intrinsic tags, references and `this` as JSXIdentifier.
            if name == "this" {
                return Ok(JSXElementName::new_this_expression(span, builder));
            }
            if !name.contains('-')
                && name
                    .as_bytes()
                    .first()
                    .is_some_and(|byte| !byte.is_ascii() || *byte < b'a')
            {
                return Ok(JSXElementName::new_identifier_reference(
                    span,
                    Ident::from_str_in(&name, builder),
                    builder,
                ));
            }
            Ok(JSXElementName::new_identifier(
                span,
                Str::from_str_in(&name, builder),
                builder,
            ))
        }
        "JSXNamespacedName" => {
            let namespace = read_jsx_identifier(
                obj.get_named_property("namespace")?,
                builder,
                positions,
                &format!("{path}.namespace"),
            )?;
            let name = read_jsx_identifier(
                obj.get_named_property("name")?,
                builder,
                positions,
                &format!("{path}.name"),
            )?;
            Ok(JSXElementName::new_namespaced_name(
                span, namespace, name, builder,
            ))
        }
        "JSXMemberExpression" => {
            let object = read_jsx_member_object(
                obj.get_named_property("object")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.object"),
            )?;
            let property = read_jsx_identifier(
                obj.get_named_property("property")?,
                builder,
                positions,
                &format!("{path}.property"),
            )?;
            Ok(JSXElementName::new_member_expression(
                span, object, property, builder,
            ))
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported JSX element name `{other}`"
        ))),
    }
}

fn read_jsx_attributes<'js, 'a>(
    array: Array<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, JSXAttributeItem<'a>>> {
    if usize::try_from(array.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: array exceeds node budget"
        )));
    }
    let mut result = ArenaVec::new_in(builder);
    for index in 0..array.len() {
        let item_path = format!("{path}[{index}]");
        context.consume(options.max_nodes, &item_path)?;
        let value: Unknown<'js> = array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing attribute")))?;
        let item = cast_object(value, &item_path)?;
        let kind = read_required_string(&item, "type", &item_path)?;
        let span = read_span(&item, &item_path, positions)?;
        if kind == "JSXSpreadAttribute" {
            let argument = read_expression(
                item.get_named_property("argument")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.argument"),
            )?;
            result.push(JSXAttributeItem::new_spread_attribute(
                span, argument, builder,
            ));
            continue;
        }
        if kind != "JSXAttribute" {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.type: unsupported JSX attribute `{kind}`"
            )));
        }
        let name_path = format!("{item_path}.name");
        let name_obj = cast_object(item.get_named_property("name")?, &name_path)?;
        let name_span = read_span(&name_obj, &name_path, positions)?;
        let attr_name = match read_required_string(&name_obj, "type", &name_path)?.as_str() {
            "JSXIdentifier" => {
                let name = read_required_string(&name_obj, "name", &name_path)?;
                JSXAttributeName::new_identifier(
                    name_span,
                    Str::from_str_in(&name, builder),
                    builder,
                )
            }
            "JSXNamespacedName" => {
                let namespace = read_jsx_identifier(
                    name_obj.get_named_property("namespace")?,
                    builder,
                    positions,
                    &format!("{name_path}.namespace"),
                )?;
                let name = read_jsx_identifier(
                    name_obj.get_named_property("name")?,
                    builder,
                    positions,
                    &format!("{name_path}.name"),
                )?;
                JSXAttributeName::new_namespaced_name(name_span, namespace, name, builder)
            }
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{name_path}.type: unsupported JSX attribute name `{other}`"
                )));
            }
        };
        let raw: Unknown<'js> = item.get_named_property("value")?;
        let attr_value = match raw.get_type()? {
            ValueType::Null | ValueType::Undefined => None,
            _ => {
                let value_path = format!("{item_path}.value");
                let value_obj = cast_object(raw, &value_path)?;
                let value_span = read_span(&value_obj, &value_path, positions)?;
                match read_required_string(&value_obj, "type", &value_path)?.as_str() {
                    "Literal" => {
                        let text = value_obj.get::<Utf16String>("value")?.ok_or_else(|| {
                            napi::Error::from_reason(format!("{value_path}.value: expected string"))
                        })?;
                        let raw = read_jsx_raw(
                            &value_obj,
                            value_span,
                            builder,
                            positions,
                            &value_path,
                            |raw| {
                                let Some(quote @ ('"' | '\'')) = raw.chars().next() else {
                                    return false;
                                };
                                raw[1..].strip_suffix(quote).is_some_and(|body| {
                                    !body.contains(quote)
                                        && body.encode_utf16().eq(text.iter().copied())
                                })
                            },
                        )?;
                        let mut js = JSStrBuilder::new_in(builder);
                        js.push_utf16(&text);
                        Some(JSXAttributeValue::new_string_literal(
                            value_span,
                            js.into_js_str(),
                            raw,
                            builder,
                        ))
                    }
                    "JSXExpressionContainer" => {
                        let expression_path = format!("{value_path}.expression");
                        let expression_value: Unknown<'js> =
                            value_obj.get_named_property("expression")?;
                        let expression_obj = cast_object(expression_value, &expression_path)?;
                        let expression =
                            if read_required_string(&expression_obj, "type", &expression_path)?
                                == "JSXEmptyExpression"
                            {
                                JSXExpression::new_empty_expression(
                                    read_span(&expression_obj, &expression_path, positions)?,
                                    builder,
                                )
                            } else {
                                read_expression(
                                    expression_value,
                                    builder,
                                    options,
                                    positions,
                                    context,
                                    depth + 1,
                                    &expression_path,
                                )?
                                .into()
                            };
                        Some(JSXAttributeValue::new_expression_container(
                            value_span, expression, builder,
                        ))
                    }
                    "JSXElement" | "JSXFragment" => {
                        let nested = read_expression(
                            raw,
                            builder,
                            options,
                            positions,
                            context,
                            depth + 1,
                            &value_path,
                        )?;
                        match nested {
                            Expression::JSXElement(node) => Some(JSXAttributeValue::Element(node)),
                            Expression::JSXFragment(node) => {
                                Some(JSXAttributeValue::Fragment(node))
                            }
                            _ => {
                                return Err(napi::Error::from_reason(format!(
                                    "{value_path}: expected JSX attribute child"
                                )));
                            }
                        }
                    }
                    other => {
                        return Err(napi::Error::from_reason(format!(
                            "{value_path}.type: unsupported JSX attribute value `{other}`"
                        )));
                    }
                }
            }
        };
        result.push(JSXAttributeItem::new_attribute(
            span, attr_name, attr_value, builder,
        ));
    }
    Ok(result)
}

fn read_jsx_fragment<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let opening_value: Unknown<'js> = obj.get_named_property("openingFragment")?;
    let opening_obj = cast_object(opening_value, &format!("{path}.openingFragment"))?;
    let opening_span = read_span(&opening_obj, &format!("{path}.openingFragment"), positions)?;
    let closing_value: Unknown<'js> = obj.get_named_property("closingFragment")?;
    let closing_obj = cast_object(closing_value, &format!("{path}.closingFragment"))?;
    let closing_span = read_span(&closing_obj, &format!("{path}.closingFragment"), positions)?;
    let children_array: Array<'js> = obj.get_named_property("children")?;
    let mut children = ArenaVec::new_in(builder);
    for index in 0..children_array.len() {
        let child_path = format!("{path}.children[{index}]");
        let child: Unknown<'js> = children_array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{child_path}: missing child")))?;
        let child_obj = cast_object(child, &child_path)?;
        let child_kind = read_required_string(&child_obj, "type", &child_path)?;
        let child_span = read_span(&child_obj, &child_path, positions)?;
        match child_kind.as_str() {
            "JSXText" => {
                children.push(read_jsx_text(
                    &child_obj,
                    child_span,
                    builder,
                    positions,
                    &child_path,
                )?);
            }
            "JSXExpressionContainer" => {
                let expression_value: Unknown<'js> = child_obj.get_named_property("expression")?;
                let expression_path = format!("{child_path}.expression");
                let expression_obj = cast_object(expression_value, &expression_path)?;
                let expression = if read_required_string(&expression_obj, "type", &expression_path)?
                    == "JSXEmptyExpression"
                {
                    JSXExpression::new_empty_expression(
                        read_span(&expression_obj, &expression_path, positions)?,
                        builder,
                    )
                } else {
                    read_expression(
                        expression_value,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &format!("{child_path}.expression"),
                    )?
                    .into()
                };
                children.push(JSXChild::new_expression_container(
                    child_span, expression, builder,
                ));
            }
            "JSXSpreadChild" => {
                let expression = read_expression(
                    child_obj.get_named_property("expression")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{child_path}.expression"),
                )?;
                children.push(JSXChild::new_spread(child_span, expression, builder));
            }
            "JSXElement" | "JSXFragment" => {
                let nested = read_expression(
                    child,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &child_path,
                )?;
                match nested {
                    Expression::JSXElement(node) => children.push(JSXChild::Element(node)),
                    Expression::JSXFragment(node) => children.push(JSXChild::Fragment(node)),
                    _ => {
                        return Err(napi::Error::from_reason(format!(
                            "{child_path}: expected JSX child expression"
                        )));
                    }
                }
            }
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{child_path}.type: unsupported JSX child `{other}`"
                )));
            }
        }
    }
    Ok(Expression::new_jsx_fragment(
        span,
        JSXOpeningFragment::new(opening_span, builder),
        children,
        JSXClosingFragment::new(closing_span, builder),
        builder,
    ))
}

fn read_jsx_element<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let opening_value: Unknown<'js> = obj.get_named_property("openingElement")?;
    let opening_obj = cast_object(opening_value, &format!("{path}.openingElement"))?;
    let opening_path = format!("{path}.openingElement");
    let opening_span = read_span(&opening_obj, &opening_path, positions)?;
    let attrs: Array<'js> = opening_obj.get_named_property("attributes")?;
    let attributes = read_jsx_attributes(
        attrs,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{opening_path}.attributes"),
    )?;
    let name = read_jsx_name(
        opening_obj.get_named_property("name")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{opening_path}.name"),
    )?;
    let type_arguments = read_type_arguments(
        &opening_obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        &opening_path,
    )?;
    let opening = JSXOpeningElement::boxed(opening_span, name, type_arguments, attributes, builder);
    let children_array: Array<'js> = obj.get_named_property("children")?;
    let mut children = ArenaVec::new_in(builder);
    for index in 0..children_array.len() {
        let child_path = format!("{path}.children[{index}]");
        let child: Unknown<'js> = children_array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{child_path}: missing child")))?;
        let child_obj = cast_object(child, &child_path)?;
        let child_kind = read_required_string(&child_obj, "type", &child_path)?;
        let child_span = read_span(&child_obj, &child_path, positions)?;
        match child_kind.as_str() {
            "JSXText" => {
                children.push(read_jsx_text(
                    &child_obj,
                    child_span,
                    builder,
                    positions,
                    &child_path,
                )?);
            }
            "JSXExpressionContainer" => {
                let expression_value: Unknown<'js> = child_obj.get_named_property("expression")?;
                let expression = if expression_value.get_type()? == ValueType::Object {
                    let expression_obj =
                        cast_object(expression_value, &format!("{child_path}.expression"))?;
                    if read_required_string(
                        &expression_obj,
                        "type",
                        &format!("{child_path}.expression"),
                    )? == "JSXEmptyExpression"
                    {
                        JSXExpression::new_empty_expression(
                            read_span(
                                &expression_obj,
                                &format!("{child_path}.expression"),
                                positions,
                            )?,
                            builder,
                        )
                    } else {
                        read_expression(
                            expression_value,
                            builder,
                            options,
                            positions,
                            context,
                            depth + 1,
                            &format!("{child_path}.expression"),
                        )?
                        .into()
                    }
                } else {
                    return Err(napi::Error::from_reason(format!(
                        "{child_path}.expression: expected object"
                    )));
                };
                children.push(JSXChild::new_expression_container(
                    child_span, expression, builder,
                ));
            }
            "JSXSpreadChild" => {
                let expression = read_expression(
                    child_obj.get_named_property("expression")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{child_path}.expression"),
                )?;
                children.push(JSXChild::new_spread(child_span, expression, builder));
            }
            "JSXElement" | "JSXFragment" => {
                let nested = read_expression(
                    child,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &child_path,
                )?;
                match nested {
                    Expression::JSXElement(node) => children.push(JSXChild::Element(node)),
                    Expression::JSXFragment(node) => children.push(JSXChild::Fragment(node)),
                    _ => {
                        return Err(napi::Error::from_reason(format!(
                            "{child_path}: expected JSX child expression"
                        )));
                    }
                }
            }
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{child_path}.type: unsupported JSX child `{other}`"
                )));
            }
        }
    }
    let closing_value: Unknown<'js> = obj.get_named_property("closingElement")?;
    let closing = match closing_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => {
            let closing_obj = cast_object(closing_value, &format!("{path}.closingElement"))?;
            let closing_path = format!("{path}.closingElement");
            let closing_span = read_span(&closing_obj, &closing_path, positions)?;
            let close_name = read_jsx_name(
                closing_obj.get_named_property("name")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{closing_path}.name"),
            )?;
            Some(JSXClosingElement::boxed(closing_span, close_name, builder))
        }
    };
    Ok(Expression::new_jsx_element(
        span, opening, children, closing, builder,
    ))
}

fn read_class_property_key<'js, 'a>(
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

fn read_type_arguments<'js, 'a>(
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

fn read_accessibility<'js>(obj: &Object<'js>, path: &str) -> napi::Result<Option<TSAccessibility>> {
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

fn read_decorators<'js, 'a>(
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

fn read_class<'js, 'a>(
    obj: &Object<'js>, span: Span, kind: ClassType, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, Class<'a>>> {
    let id_value: Unknown<'js> = obj.get_named_property("id")?;
    let id = match id_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_binding_identifier(
            id_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.id"),
        )?),
    };
    let super_value: Unknown<'js> = obj.get_named_property("superClass")?;
    let heritage = match super_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(ClassHeritage::new(
            read_expression(
                super_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.superClass"),
            )?,
            read_type_arguments(
                obj,
                "superTypeArguments",
                builder,
                options,
                positions,
                context,
                depth + 1,
                path,
            )?,
            builder,
        )),
    };
    let type_parameters = read_ts_type_parameters(
        obj.get_named_property("typeParameters")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.typeParameters"),
    )?;
    let mut implements = ArenaVec::new_in(builder);
    let clauses: Unknown<'js> = obj.get_named_property("implements")?;
    if !matches!(clauses.get_type()?, ValueType::Null | ValueType::Undefined) {
        let clauses: Array<'js> = unsafe { clauses.cast()? };
        if clauses.len() as usize > options.max_nodes {
            return Err(napi::Error::from_reason(format!(
                "{path}.implements: array exceeds node budget"
            )));
        }
        for index in 0..clauses.len() {
            let item_path = format!("{path}.implements[{index}]");
            let value = clauses.get(index)?.ok_or_else(|| {
                napi::Error::from_reason(format!("{item_path}: missing implemented type"))
            })?;
            context.enter(value, options.max_nodes, &item_path)?;
            let result = (|| {
                let item = cast_object(value, &item_path)?;
                if read_required_string(&item, "type", &item_path)? != "TSClassImplements" {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.type: expected TSClassImplements"
                    )));
                }
                let name = read_ts_type_name(
                    item.get_named_property("expression")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 2,
                    &format!("{item_path}.expression"),
                )?;
                let arguments = read_type_arguments(
                    &item,
                    "typeArguments",
                    builder,
                    options,
                    positions,
                    context,
                    depth + 2,
                    &item_path,
                )?;
                Ok(TSClassImplements::new(
                    read_span(&item, &item_path, positions)?,
                    name,
                    arguments,
                    builder,
                ))
            })();
            context.leave();
            implements.push(result?);
        }
    }
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let body_obj = cast_object(body_value, &format!("{path}.body"))?;
    if read_required_string(&body_obj, "type", &format!("{path}.body"))? != "ClassBody" {
        return Err(napi::Error::from_reason(format!(
            "{path}.body.type: expected ClassBody"
        )));
    }
    let body_span = read_span(&body_obj, &format!("{path}.body"), positions)?;
    let elements: Array<'js> = body_obj.get_named_property("body")?;
    if usize::try_from(elements.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.body.body: array exceeds node budget"
        )));
    }
    let mut class_elements = ArenaVec::new_in(builder);
    for index in 0..elements.len() {
        let item_path = format!("{path}.body.body[{index}]");
        let value: Unknown<'js> = elements.get(index)?.ok_or_else(|| {
            napi::Error::from_reason(format!("{item_path}: missing class element"))
        })?;
        let item = cast_object(value, &item_path)?;
        let item_kind = read_required_string(&item, "type", &item_path)?;
        if item_kind == "TSIndexSignature" {
            context.enter(value, options.max_nodes, &item_path)?;
            let signature = read_ts_member(
                value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &item_path,
            );
            context.leave();
            let TSSignature::TSIndexSignature(signature) = signature? else {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: expected TSIndexSignature"
                )));
            };
            class_elements.push(ClassElement::TSIndexSignature(signature));
            continue;
        }
        if item_kind == "StaticBlock" {
            let block_span = read_span(&item, &item_path, positions)?;
            let statements = read_statement_array(
                item.get_named_property("body")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.body"),
            )?;
            class_elements.push(ClassElement::new_static_block(
                block_span, statements, builder,
            ));
            continue;
        }
        if matches!(
            item_kind.as_str(),
            "MethodDefinition" | "TSAbstractMethodDefinition"
        ) {
            let element_span = read_span(&item, &item_path, positions)?;
            let computed = item.get::<bool>("computed")?.unwrap_or(false);
            let key = if computed {
                PropertyKey::from(read_expression(
                    item.get_named_property("key")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.key"),
                )?)
            } else {
                read_class_property_key(
                    item.get_named_property("key")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.key"),
                )?
            };
            let method_kind = match item.get::<String>("kind")?.as_deref().unwrap_or("method") {
                "constructor" => MethodDefinitionKind::Constructor,
                "get" => MethodDefinitionKind::Get,
                "set" => MethodDefinitionKind::Set,
                _ => MethodDefinitionKind::Method,
            };
            let function_value: Unknown<'js> = item.get_named_property("value")?;
            let function_path = format!("{item_path}.value");
            let function_obj = cast_object(function_value, &function_path)?;
            let function_span = read_span(&function_obj, &function_path, positions)?;
            let body_may_be_missing = read_required_string(&function_obj, "type", &function_path)?
                == "TSEmptyBodyFunctionExpression";
            let function = read_function_expression(
                &function_obj,
                function_span,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &function_path,
                body_may_be_missing,
            )?;
            let Expression::FunctionExpression(function) = function else {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.value: expected FunctionExpression"
                )));
            };
            class_elements.push(ClassElement::new_method_definition(
                element_span,
                if item_kind == "TSAbstractMethodDefinition" {
                    MethodDefinitionType::TSAbstractMethodDefinition
                } else {
                    MethodDefinitionType::MethodDefinition
                },
                read_decorators(
                    &item,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?,
                key,
                function,
                method_kind,
                computed,
                item.get::<bool>("static")?.unwrap_or(false),
                item.get::<bool>("override")?.unwrap_or(false),
                item.get::<bool>("optional")?.unwrap_or(false),
                read_accessibility(&item, &item_path)?,
                builder,
            ));
            continue;
        }
        if !matches!(
            item_kind.as_str(),
            "PropertyDefinition"
                | "FieldDefinition"
                | "TSAbstractPropertyDefinition"
                | "AccessorProperty"
                | "TSAbstractAccessorProperty"
        ) {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.type: unsupported class element `{item_kind}`"
            )));
        }
        let element_span = read_span(&item, &item_path, positions)?;
        let computed = item.get::<bool>("computed")?.unwrap_or(false);
        let key = if computed {
            PropertyKey::from(read_expression(
                item.get_named_property("key")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.key"),
            )?)
        } else {
            read_class_property_key(
                item.get_named_property("key")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.key"),
            )?
        };
        let value_field: Unknown<'js> = item.get_named_property("value")?;
        let initializer = match value_field.get_type()? {
            ValueType::Null | ValueType::Undefined => None,
            _ => Some(read_expression(
                value_field,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.value"),
            )?),
        };
        let is_static = item.get::<bool>("static")?.unwrap_or(false);
        let decorators = read_decorators(
            &item,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?;
        let annotation = read_ts_annotation(
            item.get_named_property("typeAnnotation")?,
            builder,
            options,
            positions,
            context,
            depth + 2,
            &format!("{item_path}.typeAnnotation"),
        )?;
        let is_override = item.get::<bool>("override")?.unwrap_or(false);
        let definite = item.get::<bool>("definite")?.unwrap_or(false);
        let accessibility = read_accessibility(&item, &item_path)?;
        let element = match item_kind.as_str() {
            "AccessorProperty" | "TSAbstractAccessorProperty" => {
                ClassElement::new_accessor_property(
                    element_span,
                    if item_kind == "TSAbstractAccessorProperty" {
                        AccessorPropertyType::TSAbstractAccessorProperty
                    } else {
                        AccessorPropertyType::AccessorProperty
                    },
                    decorators,
                    key,
                    annotation,
                    initializer,
                    computed,
                    is_static,
                    is_override,
                    definite,
                    accessibility,
                    builder,
                )
            }
            _ => ClassElement::new_property_definition(
                element_span,
                if item_kind == "TSAbstractPropertyDefinition" {
                    PropertyDefinitionType::TSAbstractPropertyDefinition
                } else {
                    PropertyDefinitionType::PropertyDefinition
                },
                decorators,
                key,
                annotation,
                initializer,
                computed,
                is_static,
                item.get::<bool>("declare")?.unwrap_or(false),
                is_override,
                item.get::<bool>("optional")?.unwrap_or(false),
                definite,
                item.get::<bool>("readonly")?.unwrap_or(false),
                accessibility,
                builder,
            ),
        };
        class_elements.push(element);
    }
    Ok(Class::boxed(
        span,
        kind,
        read_decorators(obj, builder, options, positions, context, depth, path)?,
        id,
        type_parameters,
        heritage,
        implements,
        ClassBody::boxed(body_span, class_elements, builder),
        obj.get::<bool>("abstract")?.unwrap_or(false),
        obj.get::<bool>("declare")?.unwrap_or(false),
        builder,
    ))
}

fn read_class_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    Ok(Statement::ClassDeclaration(read_class(
        obj,
        span,
        ClassType::ClassDeclaration,
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?))
}

fn read_class_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    Ok(Expression::ClassExpression(read_class(
        obj,
        span,
        ClassType::ClassExpression,
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?))
}

fn read_label<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<Option<LabelIdentifier<'a>>> {
    let value: Unknown<'js> = obj.get_named_property("label")?;
    if matches!(value.get_type()?, ValueType::Undefined | ValueType::Null) {
        return Ok(None);
    }
    let label_path = format!("{path}.label");
    let label = cast_object(value, &label_path)?;
    let span = read_span(&label, &label_path, positions)?;
    let name = read_required_string(&label, "name", &label_path)?;
    Ok(Some(LabelIdentifier::new(
        span,
        builder.allocator().alloc_str(&name),
        builder,
    )))
}

fn read_block_statement_boxed<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, BlockStatement<'a>>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "BlockStatement" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected BlockStatement"
            )));
        }
        let span = read_span(&obj, path, positions)?;
        let statements = read_statement_array(
            obj.get_named_property("body")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.body"),
        )?;
        Ok(BlockStatement::boxed(span, statements, builder))
    })();
    context.leave();
    result
}

fn read_try_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let block_value: Unknown<'js> = obj.get_named_property("block")?;
    let block = read_block_statement_boxed(
        block_value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.block"),
    )?;
    let handler_value: Unknown<'js> = obj.get_named_property("handler")?;
    let handler = match handler_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_catch_clause(
            handler_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.handler"),
        )?),
    };
    let finalizer_value: Unknown<'js> = obj.get_named_property("finalizer")?;
    let finalizer = match finalizer_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_block_statement_boxed(
            finalizer_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.finalizer"),
        )?),
    };
    if handler.is_none() && finalizer.is_none() {
        return Err(napi::Error::from_reason(format!(
            "{path}: try requires handler or finalizer"
        )));
    }
    Ok(Statement::new_try_statement(
        span, block, handler, finalizer, builder,
    ))
}

fn read_catch_clause<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, CatchClause<'a>>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "CatchClause" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected CatchClause"
            )));
        }
        let span = read_span(&obj, path, positions)?;
        let param_value: Unknown<'js> = obj.get_named_property("param")?;
        let param = match param_value.get_type()? {
            ValueType::Null | ValueType::Undefined => None,
            _ => {
                let param_path = format!("{path}.param");
                let param_obj = cast_object(param_value, &param_path)?;
                let param_span = read_span(&param_obj, &param_path, positions)?;
                let pattern = read_binding_pattern(
                    param_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &param_path,
                )?;
                let annotation = read_ts_annotation(
                    param_obj.get_named_property("typeAnnotation")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 2,
                    &format!("{param_path}.typeAnnotation"),
                )?;
                Some(CatchParameter::new(
                    param_span, pattern, annotation, builder,
                ))
            }
        };
        let body = read_block_statement_boxed(
            obj.get_named_property("body")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.body"),
        )?;
        Ok(CatchClause::boxed(span, param, body, builder))
    })();
    context.leave();
    result
}

fn read_switch_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let discriminant = read_child_expression(
        obj,
        "discriminant",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    let items: Array<'js> = obj.get_named_property("cases")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.cases: array exceeds node budget"
        )));
    }
    let mut cases = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.cases[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing case")))?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result = (|| {
            let item = cast_object(value, &item_path)?;
            if read_required_string(&item, "type", &item_path)? != "SwitchCase" {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: expected SwitchCase"
                )));
            }
            let case_span = read_span(&item, &item_path, positions)?;
            let test = read_optional_expression_field(
                &item, "test", builder, options, positions, context, depth, &item_path,
            )?;
            let consequent: Array<'js> = item.get_named_property("consequent")?;
            let consequent = read_statement_array(
                consequent,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.consequent"),
            )?;
            Ok::<_, napi::Error>(SwitchCase::new(case_span, test, consequent, builder))
        })();
        context.leave();
        cases.push(result?);
    }
    Ok(Statement::new_switch_statement(
        span,
        discriminant,
        cases,
        builder,
    ))
}

fn read_variable_kind<'js>(obj: &Object<'js>, path: &str) -> napi::Result<VariableDeclarationKind> {
    match read_required_string(obj, "kind", path)?.as_str() {
        "var" => Ok(VariableDeclarationKind::Var),
        "let" => Ok(VariableDeclarationKind::Let),
        "const" => Ok(VariableDeclarationKind::Const),
        "using" => Ok(VariableDeclarationKind::Using),
        "await using" => Ok(VariableDeclarationKind::AwaitUsing),
        other => Err(napi::Error::from_reason(format!(
            "{path}.kind: unsupported variable kind `{other}`"
        ))),
    }
}

fn read_variable_declaration_object<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<(
    Span,
    VariableDeclarationKind,
    ArenaVec<'a, VariableDeclarator<'a>>,
)> {
    let span = read_span(obj, path, positions)?;
    let kind = read_variable_kind(obj, path)?;
    let items: Array<'js> = obj.get_named_property("declarations")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.declarations: array exceeds node budget"
        )));
    }
    let mut declarations = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.declarations[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing declarator")))?;
        declarations.push(read_variable_declarator(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?);
    }
    if declarations.is_empty() {
        return Err(napi::Error::from_reason(format!(
            "{path}.declarations: expected at least one declarator"
        )));
    }
    Ok((span, kind, declarations))
}

fn read_for_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let init_value: Unknown<'js> = obj.get_named_property("init")?;
    let init = match init_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        ValueType::Object => {
            let init_path = format!("{path}.init");
            context.enter(init_value, options.max_nodes, &init_path)?;
            let result = (|| {
                let init_obj = cast_object(init_value, &init_path)?;
                let init_kind = read_required_string(&init_obj, "type", &init_path)?;
                if init_kind == "VariableDeclaration" {
                    let (span, kind, declarations) = read_variable_declaration_object(
                        &init_obj,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &init_path,
                    )?;
                    Ok(ForStatementInit::new_variable_declaration(
                        span,
                        kind,
                        declarations,
                        false,
                        builder,
                    ))
                } else {
                    read_expression_object(
                        &init_obj,
                        &init_kind,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &init_path,
                    )
                    .map(ForStatementInit::from)
                }
            })();
            context.leave();
            Some(result?)
        }
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.init: expected null, undefined, or object, got {other:?}"
            )));
        }
    };
    let test = read_optional_expression_field(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    let update = read_optional_expression_field(
        obj, "update", builder, options, positions, context, depth, path,
    )?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_for_statement(
        span, init, test, update, body, builder,
    ))
}

fn read_for_in_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    is_for_of: bool,
) -> napi::Result<Statement<'a>> {
    let left_value: Unknown<'js> = obj.get_named_property("left")?;
    let left_path = format!("{path}.left");
    context.enter(left_value, options.max_nodes, &left_path)?;
    let result = (|| {
        let left_obj = cast_object(left_value, &left_path)?;
        let left_kind = read_required_string(&left_obj, "type", &left_path)?;
        if left_kind == "VariableDeclaration" {
            let (span, kind, declarations) = read_variable_declaration_object(
                &left_obj,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &left_path,
            )?;
            Ok(ForStatementLeft::new_variable_declaration(
                span,
                kind,
                declarations,
                false,
                builder,
            ))
        } else {
            read_assignment_target_object(
                &left_obj,
                &left_kind,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &left_path,
            )
            .map(ForStatementLeft::from)
        }
    })();
    context.leave();
    let left = result?;
    let right = read_child_expression(
        obj, "right", builder, options, positions, context, depth, path,
    )?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    if is_for_of {
        Ok(Statement::new_for_of_statement(
            span,
            obj.get::<bool>("await")?.unwrap_or(false),
            left,
            right,
            body,
            builder,
        ))
    } else {
        Ok(Statement::new_for_in_statement(
            span, left, right, body, builder,
        ))
    }
}

fn read_optional_expression_field<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<Expression<'a>>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    match value.get_type()? {
        ValueType::Null | ValueType::Undefined => Ok(None),
        _ => read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.{field}"),
        )
        .map(Some),
    }
}

fn read_required_statement_field<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        return Err(napi::Error::from_reason(format!(
            "{path}.{field}: required statement is null or undefined"
        )));
    }
    read_statement(
        value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.{field}"),
    )
}

fn read_function_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    allow_anonymous: bool,
) -> napi::Result<Statement<'a>> {
    let (id, generator, is_async, type_parameters, this_param, params, return_type, body) =
        read_function_parts(
            obj, span, builder, options, positions, context, depth, path, false,
        )?;
    if id.is_none() && !allow_anonymous {
        return Err(napi::Error::from_reason(format!(
            "{path}.id: function declaration requires an Identifier"
        )));
    }
    let mut statement = Statement::new_function_declaration(
        span,
        FunctionType::FunctionDeclaration,
        id,
        generator,
        is_async,
        false,
        type_parameters,
        this_param,
        params,
        return_type,
        body,
        builder,
    );
    if let Statement::FunctionDeclaration(node) = &mut statement {
        node.pure = context.no_side_effects_starts.remove(&span.start);
    }
    Ok(statement)
}

fn read_function_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    body_may_be_missing: bool,
) -> napi::Result<Expression<'a>> {
    let (id, generator, is_async, type_parameters, this_param, params, return_type, body) =
        read_function_parts(
            obj,
            span,
            builder,
            options,
            positions,
            context,
            depth,
            path,
            body_may_be_missing,
        )?;
    let mut expression = Expression::new_function_expression(
        span,
        if body.is_none() {
            FunctionType::TSEmptyBodyFunctionExpression
        } else {
            FunctionType::FunctionExpression
        },
        id,
        generator,
        is_async,
        false,
        type_parameters,
        this_param,
        params,
        return_type,
        body,
        builder,
    );
    if let Expression::FunctionExpression(node) = &mut expression {
        node.pure = !body_may_be_missing && context.no_side_effects_starts.remove(&span.start);
    }
    Ok(expression)
}

fn read_function_parts<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    body_may_be_missing: bool,
) -> napi::Result<(
    Option<BindingIdentifier<'a>>,
    bool,
    bool,
    Option<oxc_allocator::Box<'a, TSTypeParameterDeclaration<'a>>>,
    Option<oxc_allocator::Box<'a, TSThisParameter<'a>>>,
    oxc_allocator::Box<'a, FormalParameters<'a>>,
    Option<oxc_allocator::Box<'a, TSTypeAnnotation<'a>>>,
    Option<oxc_allocator::Box<'a, FunctionBody<'a>>>,
)> {
    let id_value: Unknown<'js> = obj.get_named_property("id")?;
    let id = match id_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_binding_identifier(
            id_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.id"),
        )?),
    };
    let generator = obj.get::<bool>("generator")?.unwrap_or(false);
    let is_async = obj.get::<bool>("async")?.unwrap_or(false);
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
    let items: Array<'js> = obj.get_named_property("params")?;
    let this_param =
        read_ts_signature_this(&items, builder, options, positions, context, depth, path)?;
    let params = read_formal_parameter_items(
        items,
        u32::from(this_param.is_some()),
        span,
        builder,
        options,
        positions,
        context,
        depth,
        path,
        FormalParameterKind::FormalParameter,
    )?;
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let body = if body_may_be_missing
        && matches!(
            body_value.get_type()?,
            ValueType::Null | ValueType::Undefined
        ) {
        None
    } else {
        Some(read_function_body(
            body_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.body"),
        )?)
    };
    Ok((
        id,
        generator,
        is_async,
        type_parameters,
        this_param,
        params,
        return_type,
        body,
    ))
}

fn read_formal_parameters<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str, kind: FormalParameterKind,
) -> napi::Result<oxc_allocator::Box<'a, FormalParameters<'a>>> {
    read_formal_parameter_items(
        obj.get_named_property("params")?,
        0,
        read_span(obj, path, positions)?,
        builder,
        options,
        positions,
        context,
        depth,
        path,
        kind,
    )
}

fn read_formal_parameter<'js, 'a>(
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

fn read_formal_parameter_items<'js, 'a>(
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

fn read_arrow_function_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let is_async = obj.get::<bool>("async")?.unwrap_or(false);
    let params = read_formal_parameters(
        obj,
        builder,
        options,
        positions,
        context,
        depth,
        path,
        FormalParameterKind::ArrowFormalParameters,
    )?;
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let body_path = format!("{path}.body");
    context.enter(body_value, options.max_nodes, &body_path)?;
    let result = (|| {
        let body_obj = cast_object(body_value, &body_path)?;
        let body_kind = read_required_string(&body_obj, "type", &body_path)?;
        if body_kind == "BlockStatement" {
            read_function_body_object(
                &body_obj,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &body_path,
            )
            .map(ArrowFunctionBody::FunctionBody)
        } else {
            read_expression_object(
                &body_obj,
                &body_kind,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &body_path,
            )
            .map(ArrowFunctionBody::from)
        }
    })();
    context.leave();
    let body = result?;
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
    let mut expression = Expression::new_arrow_function_expression(
        span,
        is_async,
        type_parameters,
        params,
        return_type,
        body,
        builder,
    );
    if let Expression::ArrowFunctionExpression(node) = &mut expression {
        node.pure = context.no_side_effects_starts.remove(&span.start);
    }
    Ok(expression)
}

fn read_function_body<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, FunctionBody<'a>>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "BlockStatement" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected BlockStatement"
            )));
        }
        read_function_body_object(&obj, builder, options, positions, context, depth, path)
    })();
    context.leave();
    result
}

fn read_function_body_object<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, FunctionBody<'a>>> {
    let span = read_span(obj, path, positions)?;
    let (directives, statements) = read_directives_and_statements(
        obj.get_named_property("body")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.body"),
    )?;
    Ok(FunctionBody::boxed(span, directives, statements, builder))
}

fn read_binding_identifier<'js, 'a>(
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

fn read_binding_pattern<'js, 'a>(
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

fn read_binding_pattern_object<'js, 'a>(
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
                    elements.push(None);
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
                        Ok::<_, napi::Error>(BindingRestElement::boxed(rspan, arg, builder))
                    })();
                    context.leave();
                    rest = Some(result?);
                } else {
                    elements.push(Some(read_binding_pattern(
                        item,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &item_path,
                    )?));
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
                        item_obj.get::<bool>("computed")?.unwrap_or(false),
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

fn read_ts_type_name<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTypeName<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, path)?;
    let result = read_ts_type_name_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    result
}

fn read_ts_type_name_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTypeName<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    let kind = read_required_string(&obj, "type", path)?;
    read_ts_type_name_object(
        &obj, &kind, span, builder, options, positions, context, depth, path,
    )
}

fn read_ts_type_name_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTypeName<'a>> {
    match kind {
        "Identifier" => {
            let name = read_required_string(&obj, "name", path)?;
            Ok(TSTypeName::new_identifier_reference(
                span,
                Ident::from_str_in(&name, builder),
                builder,
            ))
        }
        "TSQualifiedName" => {
            let left = read_ts_type_name(
                obj.get_named_property("left")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.left"),
            )?;
            let right_obj =
                cast_object(obj.get_named_property("right")?, &format!("{path}.right"))?;
            let right_path = format!("{path}.right");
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
            Ok(TSTypeName::new_qualified_name(span, left, right, builder))
        }
        "ThisExpression" | "TSThisType" => Ok(TSTypeName::new_this_expression(span, builder)),
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported TypeScript type name `{other}`"
        ))),
    }
}

fn read_ts_query_name<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTypeQueryExprName<'a>> {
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
        if kind == "TSImportType" {
            let ty = read_ts_type_object(
                &obj, &kind, span, builder, options, positions, context, depth, path,
            )?;
            let TSType::TSImportType(import) = ty else {
                unreachable!("checked TSImportType discriminator")
            };
            Ok(TSTypeQueryExprName::TSImportType(import))
        } else {
            read_ts_type_name_object(
                &obj, &kind, span, builder, options, positions, context, depth, path,
            )
            .map(TSTypeQueryExprName::from)
        }
    })();
    context.leave();
    result
}

fn read_ts_literal_type<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<TSType<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    let kind = read_required_string(&obj, "type", path)?;
    if kind == "UnaryExpression" {
        let operator = match read_required_string(&obj, "operator", path)?.as_str() {
            "-" => UnaryOperator::UnaryNegation,
            "+" => UnaryOperator::UnaryPlus,
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{path}.operator: unsupported TypeScript literal operator `{other}`"
                )));
            }
        };
        let argument_path = format!("{path}.argument");
        let argument_obj = cast_object(obj.get_named_property("argument")?, &argument_path)?;
        if read_required_string(&argument_obj, "type", &argument_path)? != "Literal" {
            return Err(napi::Error::from_reason(format!(
                "{argument_path}.type: expected Literal"
            )));
        }
        let argument_span = read_span(&argument_obj, &argument_path, positions)?;
        let bigint = argument_obj.get::<String>("bigint")?;
        let argument = if let Some(decimal) = bigint {
            if decimal.is_empty() || !decimal.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(napi::Error::from_reason(format!(
                    "{argument_path}.bigint: expected decimal digits"
                )));
            }
            let (raw, base) = read_bigint_raw(
                &argument_obj,
                argument_span,
                &decimal,
                builder,
                positions,
                &argument_path,
            )?;
            Expression::new_big_int_literal(
                argument_span,
                Str::from_str_in(canonical_bigint_decimal(&decimal), builder),
                raw,
                base,
                builder,
            )
        } else {
            let raw_value: Unknown<'js> = argument_obj.get_named_property("value")?;
            if raw_value.get_type()? != ValueType::Number {
                return Err(napi::Error::from_reason(format!(
                    "{argument_path}.value: unary TS literal must be numeric or bigint"
                )));
            }
            let value = unsafe { raw_value.cast()? };
            let (raw, base) = read_numeric_raw(
                &argument_obj,
                argument_span,
                value,
                builder,
                positions,
                &argument_path,
            )?;
            Expression::new_numeric_literal(argument_span, value, raw, base, builder)
        };
        return Ok(TSType::new_ts_literal_type(
            span,
            TSLiteral::new_unary_expression(span, operator, argument, builder),
            builder,
        ));
    }
    if kind != "Literal" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected Literal or UnaryExpression"
        )));
    }
    if let Some(decimal) = obj.get::<String>("bigint")? {
        if decimal.is_empty() || !decimal.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(napi::Error::from_reason(format!(
                "{path}.bigint: expected decimal digits"
            )));
        }
        let (raw, base) = read_bigint_raw(&obj, span, &decimal, builder, positions, path)?;
        let literal = TSLiteral::new_big_int_literal(
            span,
            Str::from_str_in(canonical_bigint_decimal(&decimal), builder),
            raw,
            base,
            builder,
        );
        return Ok(TSType::new_ts_literal_type(span, literal, builder));
    }
    let raw_value: Unknown<'js> = obj.get_named_property("value")?;
    match raw_value.get_type()? {
        ValueType::Null => Ok(TSType::new_ts_null_keyword(span, builder)),
        ValueType::Boolean => Ok(TSType::new_ts_literal_type(
            span,
            TSLiteral::new_boolean_literal(span, unsafe { raw_value.cast()? }, builder),
            builder,
        )),
        ValueType::Number => {
            let value = unsafe { raw_value.cast()? };
            let (raw, base) = read_numeric_raw(&obj, span, value, builder, positions, path)?;
            Ok(TSType::new_ts_literal_type(
                span,
                TSLiteral::new_numeric_literal(span, value, raw, base, builder),
                builder,
            ))
        }
        ValueType::String => {
            let text: Utf16String = unsafe { raw_value.cast()? };
            let mut js = JSStrBuilder::new_in(builder);
            js.push_utf16(&text);
            let literal = TSLiteral::new_string_literal(
                span,
                js.into_js_str(),
                read_string_raw(&obj, span, &text, builder, positions, path)?,
                builder,
            );
            Ok(TSType::new_ts_literal_type(span, literal, builder))
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.value: unsupported TypeScript literal value {other:?}"
        ))),
    }
}

fn read_ts_type_parameters<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<oxc_allocator::Box<'a, TSTypeParameterDeclaration<'a>>>> {
    if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        return Ok(None);
    }
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    if read_required_string(&obj, "type", path)? != "TSTypeParameterDeclaration" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected TSTypeParameterDeclaration"
        )));
    }
    let items: Array<'js> = obj.get_named_property("params")?;
    let mut params = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.params[{index}]");
        let item = cast_object(
            items.get(index)?.ok_or_else(|| {
                napi::Error::from_reason(format!("{item_path}: missing parameter"))
            })?,
            &item_path,
        )?;
        let item_span = read_span(&item, &item_path, positions)?;
        let name = read_binding_identifier(
            item.get_named_property("name")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{item_path}.name"),
        )?;
        let constraint_value: Unknown<'js> = item.get_named_property("constraint")?;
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
                &format!("{item_path}.constraint"),
            )?)
        };
        let default_value: Unknown<'js> = item.get_named_property("default")?;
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
                &format!("{item_path}.default"),
            )?)
        };
        params.push(TSTypeParameter::new(
            item_span,
            name,
            constraint,
            default,
            item.get::<bool>("in")?.unwrap_or(false),
            item.get::<bool>("out")?.unwrap_or(false),
            item.get::<bool>("const")?.unwrap_or(false),
            builder,
        ));
    }
    Ok(Some(TSTypeParameterDeclaration::boxed(
        span, params, builder,
    )))
}

fn read_ts_type_parameter<'js, 'a>(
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

fn read_ts_import_qualifier<'js, 'a>(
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

fn read_ts_members<'js, 'a>(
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

fn read_ts_member<'js, 'a>(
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

fn read_ts_signature_key<'js, 'a>(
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

fn read_ts_signature_this<'js, 'a>(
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

fn read_ts_annotation<'js, 'a>(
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

fn read_ts_type<'js, 'a>(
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

fn read_ts_type_list<'js, 'a>(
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

fn read_ts_tuple_element<'js, 'a>(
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

fn read_ts_type_inner<'js, 'a>(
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

fn read_ts_type_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    if let Some(leaf) = read_leaf_type(kind, span, builder) {
        return Ok(leaf);
    }
    match kind {
        "TSArrayType" => read_ts_array_type(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSIndexedAccessType" => read_ts_indexed_access_type(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSInferType" => read_ts_infer_type(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSConditionalType" => read_ts_conditional_type(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSParenthesizedType" => read_ts_parenthesized_type(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSUnionType" => read_ts_union_type(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSIntersectionType" => read_ts_intersection_type(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "TSJSDocUnknownType" => Ok(TSType::new_js_doc_unknown_type(span, builder)),
        "TSJSDocNullableType" | "TSJSDocNonNullableType" => {
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            let postfix = obj.get::<bool>("postfix")?.unwrap_or(false);
            Ok(if kind == "TSJSDocNullableType" {
                TSType::new_js_doc_nullable_type(span, annotation, postfix, builder)
            } else {
                TSType::new_js_doc_non_nullable_type(span, annotation, postfix, builder)
            })
        }
        "TSTupleType" => {
            let items: Array<'js> = obj.get_named_property("elementTypes")?;
            if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
                return Err(napi::Error::from_reason(format!(
                    "{path}.elementTypes: array exceeds node budget"
                )));
            }
            let mut elements = ArenaVec::new_in(builder);
            for index in 0..items.len() {
                let item_path = format!("{path}.elementTypes[{index}]");
                let item = items.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing type"))
                })?;
                elements.push(read_ts_tuple_element(
                    item,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?);
            }
            Ok(TSType::new_ts_tuple_type(span, elements, builder))
        }
        "TSNamedTupleMember" => {
            let label_path = format!("{path}.label");
            let label_obj = cast_object(obj.get_named_property("label")?, &label_path)?;
            if read_required_string(&label_obj, "type", &label_path)? != "Identifier" {
                return Err(napi::Error::from_reason(format!(
                    "{label_path}.type: expected Identifier"
                )));
            }
            let label = IdentifierName::new(
                read_span(&label_obj, &label_path, positions)?,
                Ident::from_str_in(
                    &read_required_string(&label_obj, "name", &label_path)?,
                    builder,
                ),
                builder,
            );
            let element = read_ts_tuple_element(
                obj.get_named_property("elementType")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.elementType"),
            )?;
            if matches!(
                element,
                TSTupleElement::TSOptionalType(_) | TSTupleElement::TSRestType(_)
            ) {
                return Err(napi::Error::from_reason(format!(
                    "{path}.elementType: rest wraps the named member and optional belongs on the member"
                )));
            }
            Ok(TSType::new_ts_named_tuple_member(
                span,
                label,
                element,
                obj.get::<bool>("optional")?.unwrap_or(false),
                builder,
            ))
        }
        "TSTypeOperator" => {
            let operator = match read_required_string(&obj, "operator", path)?.as_str() {
                "keyof" => TSTypeOperatorOperator::Keyof,
                "unique" => TSTypeOperatorOperator::Unique,
                "readonly" => TSTypeOperatorOperator::Readonly,
                other => {
                    return Err(napi::Error::from_reason(format!(
                        "{path}.operator: unsupported TypeScript operator `{other}`"
                    )));
                }
            };
            Ok(TSType::new_ts_type_operator_type(
                span,
                operator,
                read_ts_type(
                    obj.get_named_property("typeAnnotation")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.typeAnnotation"),
                )?,
                builder,
            ))
        }
        "TSTypeQuery" => {
            let expr_path = format!("{path}.exprName");
            let value: Unknown<'js> = obj.get_named_property("exprName")?;
            let expr_name = read_ts_query_name(
                value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &expr_path,
            )?;
            let type_arguments = read_type_arguments(
                obj,
                "typeArguments",
                builder,
                options,
                positions,
                context,
                depth + 1,
                path,
            )?;
            Ok(TSType::new_ts_type_query(
                span,
                expr_name,
                type_arguments,
                builder,
            ))
        }
        "TSLiteralType" => read_ts_literal_type(
            obj.get_named_property("literal")?,
            builder,
            positions,
            &format!("{path}.literal"),
        ),
        "TSTypeLiteral" => {
            let signatures = read_ts_members(
                obj.get_named_property("members")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.members"),
            )?;
            Ok(TSType::new_ts_type_literal(span, signatures, builder))
        }
        "TSImportType" => {
            let source: Unknown<'js> = obj.get_named_property("source")?;
            let source_path = format!("{path}.source");
            let source_obj = cast_object(source, &source_path)?;
            let source = read_string_literal(&source_obj, builder, positions, &source_path)?;
            let qualifier_value: Unknown<'js> = obj.get_named_property("qualifier")?;
            let qualifier = if matches!(
                qualifier_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                Some(read_ts_import_qualifier(
                    qualifier_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.qualifier"),
                )?)
            };
            let options_value: Unknown<'js> = obj.get_named_property("options")?;
            let import_options = if matches!(
                options_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                let options_path = format!("{path}.options");
                let options_obj = cast_object(options_value, &options_path)?;
                if read_required_string(&options_obj, "type", &options_path)? != "ObjectExpression"
                {
                    return Err(napi::Error::from_reason(format!(
                        "{options_path}.type: expected ObjectExpression"
                    )));
                }
                let expression = read_expression(
                    options_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &options_path,
                )?;
                match expression {
                    Expression::ObjectExpression(node) => Some(node),
                    _ => {
                        return Err(napi::Error::from_reason(format!(
                            "{options_path}: expected ObjectExpression"
                        )));
                    }
                }
            };
            let type_arguments = read_type_arguments(
                obj,
                "typeArguments",
                builder,
                options,
                positions,
                context,
                depth + 1,
                path,
            )?;
            Ok(TSType::new_ts_import_type(
                span,
                source,
                import_options,
                qualifier,
                type_arguments,
                builder,
            ))
        }
        kind @ ("TSFunctionType" | "TSConstructorType") => {
            let params: Array<'js> = obj.get_named_property("params")?;
            let this_param = if kind == "TSFunctionType" {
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
            let return_path = format!("{path}.returnType");
            let return_type = read_ts_annotation(
                obj.get_named_property("returnType")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &return_path,
            )?
            .ok_or_else(|| {
                napi::Error::from_reason(format!("{return_path}: expected TSTypeAnnotation"))
            })?;
            if kind == "TSFunctionType" {
                Ok(TSType::new_ts_function_type(
                    span,
                    type_parameters,
                    this_param,
                    formal,
                    return_type,
                    builder,
                ))
            } else {
                Ok(TSType::new_ts_constructor_type(
                    span,
                    obj.get::<bool>("abstract")?.unwrap_or(false),
                    type_parameters,
                    formal,
                    return_type,
                    builder,
                ))
            }
        }
        "TSTypePredicate" => {
            let name_path = format!("{path}.parameterName");
            let name_obj = cast_object(obj.get_named_property("parameterName")?, &name_path)?;
            let name_span = read_span(&name_obj, &name_path, positions)?;
            let name_kind = read_required_string(&name_obj, "type", &name_path)?;
            let parameter_name = match name_kind.as_str() {
                "Identifier" => TSTypePredicateName::new_identifier(
                    name_span,
                    Ident::from_str_in(
                        &read_required_string(&name_obj, "name", &name_path)?,
                        builder,
                    ),
                    builder,
                ),
                "TSThisType" => TSTypePredicateName::new_this(name_span, builder),
                other => {
                    return Err(napi::Error::from_reason(format!(
                        "{name_path}.type: unsupported predicate name `{other}`"
                    )));
                }
            };
            let annotation_value: Unknown<'js> = obj.get_named_property("typeAnnotation")?;
            let annotation = if matches!(
                annotation_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                let annotation_path = format!("{path}.typeAnnotation");
                let annotation_obj = cast_object(annotation_value, &annotation_path)?;
                Some(TSTypeAnnotation::boxed(
                    read_span(&annotation_obj, &annotation_path, positions)?,
                    read_ts_type(
                        annotation_obj.get_named_property("typeAnnotation")?,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &format!("{annotation_path}.typeAnnotation"),
                    )?,
                    builder,
                ))
            };
            Ok(TSType::new_ts_type_predicate(
                span,
                parameter_name,
                obj.get::<bool>("asserts")?.unwrap_or(false),
                annotation,
                builder,
            ))
        }
        "TSTemplateLiteralType" => {
            let quasis: Array<'js> = obj.get_named_property("quasis")?;
            let types: Array<'js> = obj.get_named_property("types")?;
            if quasis.len().checked_sub(1) != Some(types.len()) {
                return Err(napi::Error::from_reason(format!(
                    "{path}.quasis: expected one more quasi than interpolated types"
                )));
            }
            let mut converted_quasis = ArenaVec::new_in(builder);
            for index in 0..quasis.len() {
                let item_path = format!("{path}.quasis[{index}]");
                let value = quasis.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing template element"))
                })?;
                let item = cast_object(value, &item_path)?;
                if read_required_string(&item, "type", &item_path)? != "TemplateElement" {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.type: expected TemplateElement"
                    )));
                }
                let quasi = read_template_element(value, builder, positions, &item_path)?;
                if quasi.tail != (index == quasis.len() - 1) {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.tail: expected only the last quasi to be the tail"
                    )));
                }
                converted_quasis.push(quasi);
            }
            let mut converted_types = ArenaVec::new_in(builder);
            for index in 0..types.len() {
                let item_path = format!("{path}.types[{index}]");
                let value = types.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing type"))
                })?;
                converted_types.push(read_ts_type(
                    value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?);
            }
            Ok(TSType::new_ts_template_literal_type(
                span,
                converted_quasis,
                converted_types,
                builder,
            ))
        }
        "TSMappedType" => {
            let key_path = format!("{path}.key");
            let key_obj = cast_object(obj.get_named_property("key")?, &key_path)?;
            if read_required_string(&key_obj, "type", &key_path)? != "Identifier" {
                return Err(napi::Error::from_reason(format!(
                    "{key_path}.type: expected Identifier"
                )));
            }
            let key = BindingIdentifier::new(
                read_span(&key_obj, &key_path, positions)?,
                builder
                    .allocator()
                    .alloc_str(&read_required_string(&key_obj, "name", &key_path)?),
                builder,
            );
            let constraint = read_ts_type(
                obj.get_named_property("constraint")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.constraint"),
            )?;
            let name_value: Unknown<'js> = obj.get_named_property("nameType")?;
            let name_type = if matches!(
                name_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                Some(read_ts_type(
                    name_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.nameType"),
                )?)
            };
            let type_value: Unknown<'js> = obj.get_named_property("typeAnnotation")?;
            let type_annotation = if matches!(
                type_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                Some(read_ts_type(
                    type_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.typeAnnotation"),
                )?)
            };
            let read_modifier =
                |field: &str| -> napi::Result<Option<TSMappedTypeModifierOperator>> {
                    let value: Unknown<'js> = obj.get_named_property(field)?;
                    match value.get_type()? {
                        ValueType::Null | ValueType::Undefined => Ok(None),
                        ValueType::Boolean => {
                            let enabled: bool = unsafe { value.cast()? };
                            Ok(enabled.then_some(TSMappedTypeModifierOperator::True))
                        }
                        ValueType::String => {
                            let modifier: String = unsafe { value.cast()? };
                            match modifier.as_str() {
                                "+" => Ok(Some(TSMappedTypeModifierOperator::Plus)),
                                "-" => Ok(Some(TSMappedTypeModifierOperator::Minus)),
                                "true" => Ok(Some(TSMappedTypeModifierOperator::True)),
                                other => Err(napi::Error::from_reason(format!(
                                    "{path}.{field}: invalid modifier `{other}`"
                                ))),
                            }
                        }
                        other => Err(napi::Error::from_reason(format!(
                            "{path}.{field}: expected boolean, string, null, or undefined, got {other:?}"
                        ))),
                    }
                };
            let optional = read_modifier("optional")?;
            let readonly = read_modifier("readonly")?;
            Ok(TSType::new_ts_mapped_type(
                span,
                key,
                constraint,
                name_type,
                type_annotation,
                optional,
                readonly,
                builder,
            ))
        }
        "TSTypeReference" => {
            let type_name = read_ts_type_name(
                obj.get_named_property("typeName")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeName"),
            )?;
            let type_arguments = read_type_arguments(
                &obj,
                "typeArguments",
                builder,
                options,
                positions,
                context,
                depth + 1,
                path,
            )?;
            Ok(TSType::new_ts_type_reference(
                span,
                type_name,
                type_arguments,
                builder,
            ))
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported TypeScript type `{other}`"
        ))),
    }
}

fn read_expression<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = read_expression_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    result
}

fn read_expression_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let obj: Object<'js> = cast_object(value, path)?;
    let kind = read_required_string(&obj, "type", path)?;
    read_expression_object(
        &obj, &kind, builder, options, positions, context, depth, path,
    )
}

fn read_expression_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    let span = read_span(&obj, path, positions)?;
    let result = match kind {
        "Identifier" => {
            let name = read_required_string(&obj, "name", path)?;
            Ok(Expression::new_identifier(
                span,
                builder.allocator().alloc_str(&name),
                builder,
            ))
        }
        "ThisExpression" => Ok(read_this_expression(span, builder)),
        "Super" => Ok(read_super(span, builder)),
        "BinaryExpression" | "LogicalExpression" => {
            let expr = if kind == "BinaryExpression" {
                read_binary_expression(
                    obj, span, builder, options, positions, context, depth, path,
                )?
            } else {
                read_logical_expression(
                    obj, span, builder, options, positions, context, depth, path,
                )?
            };
            if !context.trivia_candidates.is_empty() {
                let boundary = match &expr {
                    Expression::BinaryExpression(node) => {
                        Some((node.left.span(), node.right.span(), node.operator.as_str()))
                    }
                    Expression::LogicalExpression(node) => {
                        Some((node.left.span(), node.right.span(), node.operator.as_str()))
                    }
                    _ => None,
                };
                if let Some((left, right, operator)) = boundary {
                    context.record_infix_boundary(left, right, operator);
                }
            }
            Ok(expr)
        }
        "UnaryExpression" => read_unary_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ConditionalExpression" => read_conditional_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "CallExpression" => read_call_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "AssignmentExpression" => read_assignment_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "UpdateExpression" => read_update_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "NewExpression" => read_new_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "SequenceExpression" => read_sequence_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ParenthesizedExpression" => {
            let mut result = read_parenthesized_expression(
                obj, span, builder, options, positions, context, depth, path,
            )?;
            if let Expression::ParenthesizedExpression(parens) = &mut result {
                match &mut parens.expression {
                    Expression::FunctionExpression(f) => f.pife = true,
                    Expression::ArrowFunctionExpression(f) => f.pife = true,
                    _ => {}
                }
                if context.no_side_effects_starts.contains(&span.start)
                    && mark_function_expression(&mut parens.expression)
                {
                    context.no_side_effects_starts.remove(&span.start);
                }
            }
            Ok(result)
        }
        "TSNonNullExpression" => read_child_expression(
            &obj,
            "expression",
            builder,
            options,
            positions,
            context,
            depth,
            path,
        )
        .map(|expression| Expression::new_ts_non_null_expression(span, expression, builder)),
        "TSAsExpression" => {
            let expression = read_child_expression(
                &obj,
                "expression",
                builder,
                options,
                positions,
                context,
                depth,
                path,
            )?;
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            Ok(Expression::new_ts_as_expression(
                span, expression, annotation, builder,
            ))
        }
        "TSSatisfiesExpression" => {
            let expression = read_child_expression(
                &obj,
                "expression",
                builder,
                options,
                positions,
                context,
                depth,
                path,
            )?;
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            Ok(Expression::new_ts_satisfies_expression(
                span, expression, annotation, builder,
            ))
        }
        "TSTypeAssertion" => {
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            let expression = read_child_expression(
                &obj,
                "expression",
                builder,
                options,
                positions,
                context,
                depth,
                path,
            )?;
            Ok(Expression::new_ts_type_assertion(
                span, annotation, expression, builder,
            ))
        }
        "TSInstantiationExpression" => read_ts_instantiation_expression(
            obj, span, builder, options, positions, context, depth, path,
        ),
        "AwaitExpression" => read_await_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "FunctionExpression" => read_function_expression(
            &obj, span, builder, options, positions, context, depth, path, false,
        ),
        "ClassExpression" => read_class_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "JSXElement" => read_jsx_element(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "JSXFragment" => read_jsx_fragment(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ArrowFunctionExpression" => read_arrow_function_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ImportExpression" => read_import_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "YieldExpression" => read_yield_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "MetaProperty" => read_meta_property(&obj, span, builder, path),
        "ChainExpression" => {
            let expression = read_child_expression(
                &obj,
                "expression",
                builder,
                options,
                positions,
                context,
                depth,
                path,
            )?;
            let chain_element = match expression {
                Expression::CallExpression(call) => ChainElement::CallExpression(call),
                Expression::TSNonNullExpression(assertion) => {
                    ChainElement::TSNonNullExpression(assertion)
                }
                other => ChainElement::from(MemberExpression::try_from(other).map_err(|_| {
                    napi::Error::from_reason(format!(
                        "{path}.expression: expected member, call, or non-null expression"
                    ))
                })?),
            };
            Ok(Expression::new_chain_expression(
                span,
                chain_element,
                builder,
            ))
        }
        "TemplateLiteral" => read_template_literal(
            &obj, span, builder, options, positions, context, depth, path,
        )
        .map(|template| {
            Expression::new_template_literal(span, template.quasis, template.expressions, builder)
        }),
        "TaggedTemplateExpression" => read_tagged_template_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "ObjectExpression" => read_object_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "MemberExpression" => read_member(
            obj, span, builder, options, positions, context, depth, path, false,
        )
        .map(Expression::from),
        "ArrayExpression" => read_array_expression(
            &obj, span, builder, options, positions, context, depth, path,
        ),
        "Literal" => read_literal(&obj, span, builder, path, positions),
        other => Err(napi::Error::from_reason(format!(
            "{path}: unsupported expression type `{other}`"
        ))),
    }?;
    context.record_operand_end(result.span());
    Ok(result)
}

fn read_import_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let source = read_child_expression(
        obj, "source", builder, options, positions, context, depth, path,
    )?;
    let options_value: Unknown<'js> = obj.get_named_property("options")?;
    let options = match options_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_expression(
            options_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.options"),
        )?),
    };
    Ok(Expression::new_import_expression(
        span,
        source,
        options,
        read_import_phase(obj, path)?,
        builder,
    ))
}

fn read_meta_property<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, path: &str,
) -> napi::Result<Expression<'a>> {
    let meta: Object<'js> = cast_object(obj.get_named_property("meta")?, &format!("{path}.meta"))?;
    let property: Object<'js> = cast_object(
        obj.get_named_property("property")?,
        &format!("{path}.property"),
    )?;
    let meta_name = read_required_string(&meta, "name", &format!("{path}.meta"))?;
    let property_name = read_required_string(&property, "name", &format!("{path}.property"))?;
    match (meta_name.as_str(), property_name.as_str()) {
        ("import", "meta") => Ok(Expression::new_import_meta(span, builder)),
        ("new", "target") => Ok(Expression::new_new_target(span, builder)),
        _ => Err(napi::Error::from_reason(format!(
            "{path}: unsupported meta property `{meta_name}.{property_name}`"
        ))),
    }
}

fn read_template_element<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, item_path: &str,
) -> napi::Result<TemplateElement<'a>> {
    let item = cast_object(value, item_path)?;
    let item_span = read_span(&item, item_path, positions)?;
    let value_obj: Object<'js> = item.get_named_property("value")?;
    let raw: Utf16String = value_obj.get_named_property("raw")?;
    let raw = String::from_utf16(&raw)
        .map_err(|e| napi::Error::from_reason(format!("{item_path}.value.raw: {e}")))?;
    let cooked_value: Unknown<'js> = value_obj.get_named_property("cooked")?;
    let cooked = match cooked_value.get_type()? {
        ValueType::Null => None,
        ValueType::String => {
            let cooked: Utf16String = unsafe { cooked_value.cast()? };
            let mut js = JSStrBuilder::new_in(builder);
            js.push_utf16(&cooked);
            Some(js.into_js_str())
        }
        other => {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.value.cooked: expected String or null, got {other:?}"
            )));
        }
    };
    let tail = item.get::<bool>("tail")?.unwrap_or(false);
    Ok(TemplateElement::new(
        item_span,
        TemplateElementValue {
            raw: Str::from_str_in(&raw, builder),
            cooked,
        },
        tail,
        builder,
    ))
}

fn read_template_literal<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TemplateLiteral<'a>> {
    let quasi_values: Array<'js> = obj.get_named_property("quasis")?;
    let expression_values: Array<'js> = obj.get_named_property("expressions")?;
    let qlen = usize::try_from(quasi_values.len()).unwrap_or(usize::MAX);
    let elen = usize::try_from(expression_values.len()).unwrap_or(usize::MAX);
    if qlen > options.max_nodes || elen > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: template arrays exceed node budget"
        )));
    }
    if qlen != elen.saturating_add(1) {
        return Err(napi::Error::from_reason(format!(
            "{path}: expected one more quasi than interpolation"
        )));
    }
    let mut quasis = ArenaVec::new_in(builder);
    for index in 0..quasi_values.len() {
        let item_path = format!("{path}.quasis[{index}]");
        if !quasi_values.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = quasi_values
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing quasi")))?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result = read_template_element(value, builder, positions, &item_path);
        context.leave();
        quasis.push(result?);
    }
    let mut expressions = ArenaVec::new_in(builder);
    for index in 0..expression_values.len() {
        let item_path = format!("{path}.expressions[{index}]");
        if !expression_values.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = expression_values
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing expression")))?;
        if value.get_type()? == ValueType::Null {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: null interpolation"
            )));
        }
        expressions.push(read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?);
    }
    Ok(TemplateLiteral::new(span, quasis, expressions, builder))
}

fn read_tagged_template_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let tag = read_child_expression(
        obj, "tag", builder, options, positions, context, depth, path,
    )?;
    let quasi_value: Unknown<'js> = obj.get_named_property("quasi")?;
    context.enter(quasi_value, options.max_nodes, &format!("{path}.quasi"))?;
    let quasi_result = (|| {
        let quasi_obj = cast_object(quasi_value, &format!("{path}.quasi"))?;
        if read_required_string(&quasi_obj, "type", &format!("{path}.quasi"))? != "TemplateLiteral"
        {
            return Err(napi::Error::from_reason(format!(
                "{path}.quasi.type: expected TemplateLiteral"
            )));
        }
        let quasi_span = read_span(&quasi_obj, &format!("{path}.quasi"), positions)?;
        read_template_literal(
            &quasi_obj,
            quasi_span,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.quasi"),
        )
    })();
    context.leave();
    let quasi = quasi_result?;
    let type_arguments = read_type_arguments(
        obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        path,
    )?;
    Ok(Expression::new_tagged_template_expression(
        span,
        tag,
        type_arguments,
        quasi,
        builder,
    ))
}

fn read_child_expression<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    read_expression(
        value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.{field}"),
    )
}

fn read_update_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = match read_required_string(obj, "operator", path)?.as_str() {
        "++" => UpdateOperator::Increment,
        "--" => UpdateOperator::Decrement,
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: unsupported update operator `{other}`"
            )));
        }
    };
    let value: Unknown<'js> = obj.get_named_property("argument")?;
    let target = read_assignment_target(
        value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.argument"),
    )?;
    let target = SimpleAssignmentTarget::try_from(target).map_err(|_| {
        napi::Error::from_reason(format!(
            "{path}.argument: expected a simple assignment target"
        ))
    })?;
    let prefix = obj.get::<bool>("prefix")?.unwrap_or(false);
    Ok(Expression::new_update_expression(
        span, operator, prefix, target, builder,
    ))
}

fn read_new_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let callee = read_child_expression(
        obj, "callee", builder, options, positions, context, depth, path,
    )?;
    let arguments = read_arguments(obj, builder, options, positions, context, depth, path)?;
    let type_arguments = read_type_arguments(
        obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        path,
    )?;
    let mut expression =
        Expression::new_new_expression(span, callee, type_arguments, arguments, builder);
    if let Expression::NewExpression(node) = &mut expression {
        node.pure = context.pure_starts.remove(&span.start);
    }
    Ok(expression)
}

fn read_sequence_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let items: Array<'js> = obj.get_named_property("expressions")?;
    if items.len() == 0 {
        return Err(napi::Error::from_reason(format!(
            "{path}.expressions: expected at least one expression"
        )));
    }
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.expressions: array exceeds node budget"
        )));
    }
    let mut expressions = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.expressions[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing expression")))?;
        expressions.push(read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?);
    }
    Ok(Expression::new_sequence_expression(
        span,
        expressions,
        builder,
    ))
}

fn cast_object<'js>(value: Unknown<'js>, path: &str) -> napi::Result<Object<'js>> {
    if value.get_type()? != ValueType::Object {
        return Err(napi::Error::from_reason(format!("{path}: expected object")));
    }
    unsafe { value.cast() }
}

enum BinaryLeft<'a> {
    Expression(Expression<'a>),
    Private(oxc_ast::ast::PrivateIdentifier<'a>),
}

fn read_binary_left<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<BinaryLeft<'a>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    let path = format!("{path}.{field}");
    context.enter(value, options.max_nodes, &path)?;
    let result = (|| {
        let obj = cast_object(value, &path)?;
        let kind = read_required_string(&obj, "type", &path)?;
        if kind == "PrivateIdentifier" {
            let span = read_span(&obj, &path, positions)?;
            let name = read_required_string(&obj, "name", &path)?;
            Ok(BinaryLeft::Private(oxc_ast::ast::PrivateIdentifier::new(
                span,
                builder.allocator().alloc_str(&name),
                builder,
            )))
        } else {
            read_expression_object(
                &obj,
                &kind,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &path,
            )
            .map(BinaryLeft::Expression)
        }
    })();
    context.leave();
    result
}

fn read_binary_operator(obj: &Object<'_>, path: &str) -> napi::Result<BinaryOperator> {
    let operator: String = obj.get_named_property("operator")?;
    let operator = match operator.as_str() {
        "==" => BinaryOperator::Equality,
        "!=" => BinaryOperator::Inequality,
        "===" => BinaryOperator::StrictEquality,
        "!==" => BinaryOperator::StrictInequality,
        "<" => BinaryOperator::LessThan,
        "<=" => BinaryOperator::LessEqualThan,
        ">" => BinaryOperator::GreaterThan,
        ">=" => BinaryOperator::GreaterEqualThan,
        "+" => BinaryOperator::Addition,
        "-" => BinaryOperator::Subtraction,
        "*" => BinaryOperator::Multiplication,
        "/" => BinaryOperator::Division,
        "%" => BinaryOperator::Remainder,
        "**" => BinaryOperator::Exponential,
        "<<" => BinaryOperator::ShiftLeft,
        ">>" => BinaryOperator::ShiftRight,
        ">>>" => BinaryOperator::ShiftRightZeroFill,
        "|" => BinaryOperator::BitwiseOR,
        "^" => BinaryOperator::BitwiseXOR,
        "&" => BinaryOperator::BitwiseAnd,
        "in" => BinaryOperator::In,
        "instanceof" => BinaryOperator::Instanceof,
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: unsupported binary operator `{other}`"
            )));
        }
    };
    Ok(operator)
}

fn read_logical_operator(obj: &Object<'_>, path: &str) -> napi::Result<LogicalOperator> {
    let operator = read_required_string(obj, "operator", path)?;
    Ok(match operator.as_str() {
        "||" => LogicalOperator::Or,
        "&&" => LogicalOperator::And,
        "??" => LogicalOperator::Coalesce,
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: unsupported logical operator `{other}`"
            )));
        }
    })
}

fn read_unary_operator(obj: &Object<'_>, path: &str) -> napi::Result<UnaryOperator> {
    Ok(
        match read_required_string(obj, "operator", path)?.as_str() {
            "+" => UnaryOperator::UnaryPlus,
            "-" => UnaryOperator::UnaryNegation,
            "!" => UnaryOperator::LogicalNot,
            "~" => UnaryOperator::BitwiseNot,
            "typeof" => UnaryOperator::Typeof,
            "void" => UnaryOperator::Void,
            "delete" => UnaryOperator::Delete,
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{path}.operator: unsupported unary operator `{other}`"
                )));
            }
        },
    )
}

fn read_arguments<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, Argument<'a>>> {
    let items: Array<'js> = obj.get_named_property("arguments")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.arguments: array exceeds node budget"
        )));
    }
    let mut arguments = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.arguments[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing argument")))?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result: napi::Result<Argument<'a>> = (|| {
            let arg_obj = cast_object(value, &item_path)?;
            let kind = read_required_string(&arg_obj, "type", &item_path)?;
            if kind == "SpreadElement" {
                let arg_span = read_span(&arg_obj, &item_path, positions)?;
                let expression = read_child_expression(
                    &arg_obj,
                    "argument",
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?;
                Ok(Argument::new_spread_element(arg_span, expression, builder))
            } else {
                let expression = read_expression_object(
                    &arg_obj,
                    &kind,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?;
                Ok(Argument::from(expression))
            }
        })();
        context.leave();
        arguments.push(result?);
    }
    Ok(arguments)
}

fn read_call_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let callee = read_child_expression(
        obj, "callee", builder, options, positions, context, depth, path,
    )?;
    let arguments = read_arguments(obj, builder, options, positions, context, depth, path)?;
    let optional = obj.get::<bool>("optional")?.unwrap_or(false);
    let type_arguments = read_type_arguments(
        obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        path,
    )?;
    let mut expression =
        Expression::new_call_expression(span, callee, type_arguments, arguments, optional, builder);
    if let Expression::CallExpression(node) = &mut expression {
        node.pure = !optional && context.pure_starts.remove(&span.start);
    }
    Ok(expression)
}

fn read_assignment_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = match read_required_string(obj, "operator", path)?.as_str() {
        "=" => AssignmentOperator::Assign,
        "+=" => AssignmentOperator::Addition,
        "-=" => AssignmentOperator::Subtraction,
        "*=" => AssignmentOperator::Multiplication,
        "/=" => AssignmentOperator::Division,
        "%=" => AssignmentOperator::Remainder,
        "**=" => AssignmentOperator::Exponential,
        "<<=" => AssignmentOperator::ShiftLeft,
        ">>=" => AssignmentOperator::ShiftRight,
        ">>>=" => AssignmentOperator::ShiftRightZeroFill,
        "|=" => AssignmentOperator::BitwiseOR,
        "^=" => AssignmentOperator::BitwiseXOR,
        "&=" => AssignmentOperator::BitwiseAnd,
        "||=" => AssignmentOperator::LogicalOr,
        "&&=" => AssignmentOperator::LogicalAnd,
        "??=" => AssignmentOperator::LogicalNullish,
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: unsupported assignment operator `{other}`"
            )));
        }
    };
    let left_value: Unknown<'js> = obj.get_named_property("left")?;
    let left = read_assignment_target(
        left_value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.left"),
    )?;
    let right = read_child_expression(
        obj, "right", builder, options, positions, context, depth, path,
    )?;
    context.record_infix_boundary(left.span(), right.span(), operator.as_str());
    Ok(Expression::new_assignment_expression(
        span, operator, left, right, builder,
    ))
}

fn read_assignment_target<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result =
        read_assignment_target_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    result
}

fn read_assignment_target_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    let obj = cast_object(value, path)?;
    let kind = read_required_string(&obj, "type", path)?;
    read_assignment_target_object(
        &obj, &kind, builder, options, positions, context, depth, path,
    )
}

fn read_assignment_target_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    match kind {
        "TSAsExpression" | "TSSatisfiesExpression" | "TSNonNullExpression" | "TSTypeAssertion" => {
            let expression = read_expression_object(
                obj, kind, builder, options, positions, context, depth, path,
            )?;
            if !matches!(
                expression.get_inner_expression(),
                Expression::Identifier(_)
                    | Expression::StaticMemberExpression(_)
                    | Expression::ComputedMemberExpression(_)
                    | Expression::PrivateFieldExpression(_)
            ) {
                return Err(napi::Error::from_reason(format!(
                    "{path}.expression: expected a simple assignment target"
                )));
            }
            Ok(match expression {
                Expression::TSAsExpression(node) => AssignmentTarget::TSAsExpression(node),
                Expression::TSSatisfiesExpression(node) => {
                    AssignmentTarget::TSSatisfiesExpression(node)
                }
                Expression::TSNonNullExpression(node) => {
                    AssignmentTarget::TSNonNullExpression(node)
                }
                Expression::TSTypeAssertion(node) => AssignmentTarget::TSTypeAssertion(node),
                _ => unreachable!("guarded by TypeScript assignment target discriminator"),
            })
        }
        "Identifier" => {
            let span = read_span(&obj, path, positions)?;
            let name = read_required_string(&obj, "name", path)?;
            Ok(AssignmentTarget::new_assignment_target_identifier(
                span,
                builder.allocator().alloc_str(&name),
                builder,
            ))
        }
        "MemberExpression" => {
            let span = read_span(obj, path, positions)?;
            read_member(
                obj, span, builder, options, positions, context, depth, path, true,
            )
            .map(SimpleAssignmentTarget::from)
            .map(AssignmentTarget::from)
        }
        "ArrayPattern" => {
            read_array_assignment_target(&obj, builder, options, positions, context, depth, path)
        }
        "ObjectPattern" => {
            read_object_assignment_target(&obj, builder, options, positions, context, depth, path)
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported assignment target `{other}`"
        ))),
    }
}

fn read_array_assignment_target<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    let span = read_span(obj, path, positions)?;
    let items: Array<'js> = obj.get_named_property("elements")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.elements: array exceeds node budget"
        )));
    }
    let mut elements = ArenaVec::new_in(builder);
    let mut rest = None;
    for index in 0..items.len() {
        let item_path = format!("{path}.elements[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing element")))?;
        if value.get_type()? == ValueType::Null {
            elements.push(None);
            continue;
        }
        let item = cast_object(value, &item_path)?;
        let kind = read_required_string(&item, "type", &item_path)?;
        if kind == "RestElement" {
            if index + 1 != items.len() {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}: rest element must be last"
                )));
            }
            let rspan = read_span(&item, &item_path, positions)?;
            let target = read_assignment_target(
                item.get_named_property("argument")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.argument"),
            )?;
            rest = Some(AssignmentTargetRest::boxed(rspan, target, builder));
            continue;
        }
        let target = if kind == "AssignmentPattern" {
            let left = read_assignment_target(
                item.get_named_property("left")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.left"),
            )?;
            let init = read_expression(
                item.get_named_property("right")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.right"),
            )?;
            let default_span = read_span(&item, &item_path, positions)?;
            AssignmentTargetMaybeDefault::new_assignment_target_with_default(
                default_span,
                left,
                init,
                builder,
            )
        } else {
            AssignmentTargetMaybeDefault::from(read_assignment_target(
                value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &item_path,
            )?)
        };
        elements.push(Some(target));
    }
    Ok(AssignmentTarget::new_array_assignment_target(
        span, elements, rest, builder,
    ))
}

fn read_object_assignment_target<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    let span = read_span(obj, path, positions)?;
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
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing property")))?;
        let item = cast_object(value, &item_path)?;
        let kind = read_required_string(&item, "type", &item_path)?;
        if kind == "RestElement" {
            if index + 1 != items.len() {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}: rest property must be last"
                )));
            }
            let rspan = read_span(&item, &item_path, positions)?;
            let target = read_assignment_target(
                item.get_named_property("argument")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.argument"),
            )?;
            rest = Some(AssignmentTargetRest::boxed(rspan, target, builder));
            continue;
        }
        if kind != "Property" {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.type: expected Property or RestElement"
            )));
        }
        let property_span = read_span(&item, &item_path, positions)?;
        let computed = item.get::<bool>("computed")?.unwrap_or(false);
        let key_value: Unknown<'js> = item.get_named_property("key")?;
        let key = if computed {
            PropertyKey::from(read_expression(
                key_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.key"),
            )?)
        } else {
            read_property_key(
                key_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.key"),
            )?
        };
        let value_value: Unknown<'js> = item.get_named_property("value")?;
        let value_obj = cast_object(value_value, &format!("{item_path}.value"))?;
        let value_kind = read_required_string(&value_obj, "type", &format!("{item_path}.value"))?;
        let binding = if value_kind == "AssignmentPattern" {
            let target = read_assignment_target(
                value_obj.get_named_property("left")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.value.left"),
            )?;
            let init = read_expression(
                value_obj.get_named_property("right")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.value.right"),
            )?;
            AssignmentTargetMaybeDefault::new_assignment_target_with_default(
                read_span(&value_obj, &format!("{item_path}.value"), positions)?,
                target,
                init,
                builder,
            )
        } else {
            AssignmentTargetMaybeDefault::from(read_assignment_target(
                value_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.value"),
            )?)
        };
        if item.get::<bool>("shorthand")?.unwrap_or(false) {
            let (target, init) = match binding {
                AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(default) => {
                    let default = default.unbox();
                    (default.binding, Some(default.init))
                }
                other => (other.into_assignment_target(), None),
            };
            let (
                PropertyKey::StaticIdentifier(key),
                AssignmentTarget::AssignmentTargetIdentifier(binding),
            ) = (key, target)
            else {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}: shorthand assignment requires an identifier key and target"
                )));
            };
            if computed || key.name != binding.name {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}: shorthand assignment requires matching non-computed identifiers"
                )));
            }
            properties.push(
                AssignmentTargetProperty::new_assignment_target_property_identifier(
                    property_span,
                    binding.unbox(),
                    init,
                    builder,
                ),
            );
            continue;
        }
        properties.push(
            AssignmentTargetProperty::new_assignment_target_property_property(
                property_span,
                key,
                binding,
                computed,
                builder,
            ),
        );
    }
    Ok(AssignmentTarget::new_object_assignment_target(
        span, properties, rest, builder,
    ))
}

fn read_member<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    assignment: bool,
) -> napi::Result<MemberExpression<'a>> {
    let object = read_child_expression(
        obj, "object", builder, options, positions, context, depth, path,
    )?;
    let computed = obj.get::<bool>("computed")?.unwrap_or(false);
    let optional = obj.get::<bool>("optional")?.unwrap_or(false);
    if assignment && optional {
        return Err(napi::Error::from_reason(format!(
            "{path}.optional: optional member is not assignable"
        )));
    }
    if computed {
        let property = read_child_expression(
            obj, "property", builder, options, positions, context, depth, path,
        )?;
        return Ok(MemberExpression::new_computed_member_expression(
            span, object, property, optional, builder,
        ));
    }
    let property_path = format!("{path}.property");
    let value: Unknown<'js> = obj.get_named_property("property")?;
    context.enter(value, options.max_nodes, &property_path)?;
    let result = (|| {
        let property = cast_object(value, &property_path)?;
        let kind = read_required_string(&property, "type", &property_path)?;
        if !matches!(kind.as_str(), "Identifier" | "PrivateIdentifier") {
            return Err(napi::Error::from_reason(format!(
                "{property_path}.type: expected Identifier or PrivateIdentifier"
            )));
        }
        let name = read_required_string(&property, "name", &property_path)?;
        let name = builder.allocator().alloc_str(&name);
        let property_span = read_span(&property, &property_path, positions)?;
        if kind == "PrivateIdentifier" {
            let field = oxc_ast::ast::PrivateIdentifier::new(property_span, name, builder);
            Ok(MemberExpression::new_private_field_expression(
                span, object, field, optional, builder,
            ))
        } else {
            let property = IdentifierName::new(property_span, name, builder);
            Ok(MemberExpression::new_static_member_expression(
                span, object, property, optional, builder,
            ))
        }
    })();
    context.leave();
    result
}

fn read_array_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let elements: Array<'js> = obj.get_named_property("elements")?;
    if usize::try_from(elements.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.elements: array exceeds node budget"
        )));
    }
    let mut out = ArenaVec::new_in(builder);
    for index in 0..elements.len() {
        let element_path = format!("{path}.elements[{index}]");
        if !elements.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{element_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = elements
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{element_path}: missing element")))?;
        if value.get_type()? == ValueType::Null {
            out.push(ArrayExpressionElement::new_elision(Span::empty(0), builder));
            continue;
        }
        context.enter(value, options.max_nodes, &element_path)?;
        let result: napi::Result<ArrayExpressionElement<'a>> = (|| {
            let element_obj = cast_object(value, &element_path)?;
            let kind = read_required_string(&element_obj, "type", &element_path)?;
            if kind == "SpreadElement" {
                let element_span = read_span(&element_obj, &element_path, positions)?;
                let argument = read_child_expression(
                    &element_obj,
                    "argument",
                    builder,
                    options,
                    positions,
                    context,
                    depth,
                    &element_path,
                )?;
                Ok(ArrayExpressionElement::new_spread_element(
                    element_span,
                    argument,
                    builder,
                ))
            } else {
                let expression = read_expression_object(
                    &element_obj,
                    &kind,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &element_path,
                )?;
                Ok(ArrayExpressionElement::from(expression))
            }
        })();
        context.leave();
        out.push(result?);
    }
    Ok(Expression::new_array_expression(span, out, builder))
}

fn read_property_key<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, _depth: usize, path: &str,
) -> napi::Result<PropertyKey<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        let kind = read_required_string(&obj, "type", path)?;
        let span = read_span(&obj, path, positions)?;
        match kind.as_str() {
            "Identifier" => Ok(PropertyKey::new_static_identifier(
                span,
                builder
                    .allocator()
                    .alloc_str(&read_required_string(&obj, "name", path)?),
                builder,
            )),
            "Literal" => {
                let value: Unknown<'js> = obj.get_named_property("value")?;
                match value.get_type()? {
                    ValueType::String => {
                        let text: Utf16String = unsafe { value.cast()? };
                        let mut js = JSStrBuilder::new_in(builder);
                        js.push_utf16(&text);
                        Ok(PropertyKey::new_string_literal(
                            span,
                            js.into_js_str(),
                            read_string_raw(&obj, span, &text, builder, positions, path)?,
                            builder,
                        ))
                    }
                    ValueType::Number => {
                        let value = unsafe { value.cast()? };
                        let (raw, base) =
                            read_numeric_raw(&obj, span, value, builder, positions, path)?;
                        Ok(PropertyKey::new_numeric_literal(
                            span, value, raw, base, builder,
                        ))
                    }
                    ValueType::Boolean => Ok(PropertyKey::new_boolean_literal(
                        span,
                        unsafe { value.cast()? },
                        builder,
                    )),
                    ValueType::Null => Ok(PropertyKey::new_null_literal(span, builder)),
                    actual => Err(napi::Error::from_reason(format!(
                        "{path}.value: unsupported property key value {actual:?}"
                    ))),
                }
            }
            other => Err(napi::Error::from_reason(format!(
                "{path}.type: unsupported property key `{other}`"
            ))),
        }
    })();
    context.leave();
    result
}

fn read_object_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let properties: Array<'js> = obj.get_named_property("properties")?;
    if usize::try_from(properties.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.properties: array exceeds node budget"
        )));
    }
    let mut out = ArenaVec::new_in(builder);
    for index in 0..properties.len() {
        let item_path = format!("{path}.properties[{index}]");
        if !properties.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value = properties
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing property")))?;
        let property_obj = cast_object(value, &item_path)?;
        let property_type = read_required_string(&property_obj, "type", &item_path)?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result: napi::Result<ObjectPropertyKind<'a>> = (|| {
            let property_span = read_span(&property_obj, &item_path, positions)?;
            if property_type == "SpreadElement" {
                let argument = read_child_expression(
                    &property_obj,
                    "argument",
                    builder,
                    options,
                    positions,
                    context,
                    depth,
                    &item_path,
                )?;
                return Ok(ObjectPropertyKind::new_spread_property(
                    property_span,
                    argument,
                    builder,
                ));
            }
            if property_type != "Property" {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: expected Property or SpreadElement"
                )));
            }
            let kind = match read_required_string(&property_obj, "kind", &item_path)?.as_str() {
                "init" => PropertyKind::Init,
                "get" => PropertyKind::Get,
                "set" => PropertyKind::Set,
                other => {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.kind: unsupported property kind `{other}`"
                    )));
                }
            };
            let computed = property_obj.get::<bool>("computed")?.unwrap_or(false);
            let method = property_obj.get::<bool>("method")?.unwrap_or(false);
            let shorthand = property_obj.get::<bool>("shorthand")?.unwrap_or(false);
            let key_value: Unknown<'js> = property_obj.get_named_property("key")?;
            let key_path = format!("{item_path}.key");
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
            let value_expr = read_child_expression(
                &property_obj,
                "value",
                builder,
                options,
                positions,
                context,
                depth,
                &item_path,
            )?;
            Ok(ObjectPropertyKind::new_object_property(
                property_span,
                kind,
                key,
                value_expr,
                method,
                shorthand,
                computed,
                builder,
            ))
        })();
        context.leave();
        out.push(result?);
    }
    Ok(Expression::new_object_expression(span, out, builder))
}

fn read_string_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, value: &[u16], builder: &AstBuilder<'a>,
    positions: Option<&Positions>, path: &str,
) -> napi::Result<Option<Str<'a>>> {
    let explicit = obj.get::<Utf16String>("raw")?;
    let explicit = explicit
        .as_deref()
        .map(String::from_utf16)
        .transpose()
        .map_err(|error| napi::Error::from_reason(format!("{path}.raw: {error}")))?;
    let source = positions
        .and_then(|positions| positions.source.get(span.start as usize..span.end as usize));
    if let Some(raw) = explicit.as_deref().or(source)
        && string_spelling_matches(raw, value)
    {
        return Ok(Some(Str::from_str_in(raw, builder)));
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid string spelling or conflicts with value"
        )));
    }
    Ok(None)
}

fn string_spelling_matches(raw: &str, value: &[u16]) -> bool {
    fn decode(raw: &str, value: &[u16]) -> Option<bool> {
        let mut chars = raw.chars().peekable();
        let quote = chars.next().filter(|ch| matches!(ch, '\'' | '"'))?;
        let mut expected = value.iter().copied();
        while let Some(ch) = chars.next() {
            if ch == quote {
                return Some(chars.next().is_none() && expected.next().is_none());
            }
            let point = match ch {
                '\r' | '\n' => return None,
                '\\' => match chars.next()? {
                    '\r' => {
                        chars.next_if_eq(&'\n');
                        continue;
                    }
                    '\n' | '\u{2028}' | '\u{2029}' => continue,
                    'b' => 8,
                    'f' => 12,
                    'n' => 10,
                    'r' => 13,
                    't' => 9,
                    'v' => 11,
                    'x' => (0..2)
                        .try_fold(0, |value, _| Some(value * 16 + chars.next()?.to_digit(16)?))?,
                    'u' if chars.next_if_eq(&'{').is_some() => {
                        let mut point = chars.next()?.to_digit(16)?;
                        while chars.next_if_eq(&'}').is_none() {
                            point = point * 16 + chars.next()?.to_digit(16)?;
                            if point > 0x10ffff {
                                return None;
                            }
                        }
                        point
                    }
                    'u' => (0..4)
                        .try_fold(0, |value, _| Some(value * 16 + chars.next()?.to_digit(16)?))?,
                    first @ '0'..='7' => {
                        let mut point = first.to_digit(8)?;
                        let remaining = if first <= '3' { 2 } else { 1 };
                        for _ in 0..remaining {
                            let Some(ch) = chars.next_if(|ch| ch.is_digit(8)) else {
                                break;
                            };
                            point = point * 8 + ch.to_digit(8)?;
                        }
                        point
                    }
                    escaped => u32::from(escaped),
                },
                other => u32::from(other),
            };
            if let Ok(unit) = u16::try_from(point) {
                if expected.next() != Some(unit) {
                    return Some(false);
                }
            } else if !char::from_u32(point)?
                .encode_utf16(&mut [0; 2])
                .iter()
                .copied()
                .all(|unit| expected.next() == Some(unit))
            {
                return Some(false);
            }
        }
        None
    }
    decode(raw, value) == Some(true)
}

fn read_jsx_text<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    path: &str,
) -> napi::Result<JSXChild<'a>> {
    let text: Utf16String = obj
        .get::<Utf16String>("value")?
        .ok_or_else(|| napi::Error::from_reason(format!("{path}.value: expected string")))?;
    let text = String::from_utf16(&text)
        .map_err(|error| napi::Error::from_reason(format!("{path}.value: {error}")))?;
    if text.contains(['<', '>', '{', '}']) {
        return Err(napi::Error::from_reason(format!(
            "{path}.value: JSX text delimiters must use entity spelling"
        )));
    }
    let raw = read_jsx_raw(obj, span, builder, positions, path, |raw| raw == text)?;
    Ok(JSXChild::new_text(
        span,
        Str::from_str_in(&text, builder),
        raw,
        builder,
    ))
}

fn read_jsx_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    path: &str, matches: impl Fn(&str) -> bool,
) -> napi::Result<Option<Str<'a>>> {
    let explicit = obj.get::<Utf16String>("raw")?;
    let explicit = explicit
        .as_deref()
        .map(String::from_utf16)
        .transpose()
        .map_err(|error| napi::Error::from_reason(format!("{path}.raw: {error}")))?;
    let source = positions
        .and_then(|positions| positions.source.get(span.start as usize..span.end as usize));
    if let Some(raw) = explicit.as_deref().or(source)
        && matches(raw)
    {
        return Ok(Some(Str::from_str_in(raw, builder)));
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid JSX spelling or conflicts with value"
        )));
    }
    Ok(None)
}

fn read_bigint_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, decimal: &str, builder: &AstBuilder<'a>,
    positions: Option<&Positions>, path: &str,
) -> napi::Result<(Option<Str<'a>>, BigintBase)> {
    let explicit = obj.get::<String>("raw")?;
    let source = positions
        .and_then(|positions| positions.source.get(span.start as usize..span.end as usize));
    if let Some(raw) = explicit.as_deref().or(source)
        && let Some(base) = bigint_spelling_base(raw, decimal)
    {
        return Ok((Some(Str::from_str_in(raw, builder)), base));
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid BigInt spelling or conflicts with bigint"
        )));
    }
    Ok((None, BigintBase::Decimal))
}

fn bigint_spelling_base(raw: &str, decimal: &str) -> Option<BigintBase> {
    let raw = raw.strip_suffix('n')?;
    let (digits, radix, base) = match raw.as_bytes() {
        [b'0', b'b' | b'B', ..] => (&raw[2..], 2, BigintBase::Binary),
        [b'0', b'o' | b'O', ..] => (&raw[2..], 8, BigintBase::Octal),
        [b'0', b'x' | b'X', ..] => (&raw[2..], 16, BigintBase::Hex),
        _ => (raw, 10, BigintBase::Decimal),
    };
    let digits = strip_digit_separators(digits, radix)?;
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_digit(radix)) {
        return None;
    }
    let expected = canonical_bigint_decimal(decimal);
    if radix == 10 {
        if digits.len() > 1 && digits.starts_with('0') {
            return None;
        }
        return (digits == expected).then_some(base);
    }
    let digits = digits.trim_start_matches('0');
    // Every four base-2 or higher digits require at least one decimal digit.
    if digits.len().saturating_sub(1) / 4 > expected.len() {
        return None;
    }
    const LIMB_BASE: u64 = 1_000_000_000;
    let mut limbs = vec![0_u64];
    for digit in digits.chars() {
        let mut carry = u64::from(digit.to_digit(radix)?);
        for limb in &mut limbs {
            let expanded = *limb * u64::from(radix) + carry;
            *limb = expanded % LIMB_BASE;
            carry = expanded / LIMB_BASE;
        }
        if carry != 0 {
            limbs.push(carry);
        }
    }
    let mut expected_limbs = expected.as_bytes().rchunks(9);
    for limb in limbs {
        let chunk = expected_limbs.next().unwrap_or_default();
        let value = chunk
            .iter()
            .fold(0_u64, |value, digit| value * 10 + u64::from(digit - b'0'));
        if value != limb {
            return None;
        }
    }
    expected_limbs.next().is_none().then_some(base)
}

fn canonical_bigint_decimal(decimal: &str) -> &str {
    let trimmed = decimal.trim_start_matches('0');
    if trimmed.is_empty() { "0" } else { trimmed }
}

fn read_numeric_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, value: f64, builder: &AstBuilder<'a>,
    positions: Option<&Positions>, path: &str,
) -> napi::Result<(Option<Str<'a>>, NumberBase)> {
    let explicit = obj.get::<String>("raw")?;
    let source = positions.and_then(|positions| {
        positions
            .source
            .get(span.start as usize..span.end as usize)
            .filter(|text| !text.is_empty())
    });
    let Some(raw) = explicit.as_deref().or(source) else {
        return Ok((None, NumberBase::Decimal));
    };
    if let Some((parsed, base)) = parse_numeric_spelling(raw) {
        if parsed.to_bits() == value.to_bits() {
            return Ok((Some(Str::from_str_in(raw, builder)), base));
        }
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid numeric spelling or conflicts with value"
        )));
    }
    Ok((None, NumberBase::Decimal))
}

fn parse_numeric_spelling(raw: &str) -> Option<(f64, NumberBase)> {
    let (digits, radix, base) = match raw.as_bytes() {
        [b'0', b'b' | b'B', ..] => (&raw[2..], 2, NumberBase::Binary),
        [b'0', b'o' | b'O', ..] => (&raw[2..], 8, NumberBase::Octal),
        [b'0', b'x' | b'X', ..] => (&raw[2..], 16, NumberBase::Hex),
        [b'0', rest @ ..] if !rest.is_empty() && rest.iter().all(|b| matches!(b, b'0'..=b'7')) => {
            (&raw[1..], 8, NumberBase::Octal)
        }
        _ => (raw, 10, NumberBase::Decimal),
    };
    let clean = strip_digit_separators(digits, radix)?;
    if radix != 10 {
        return Some((parse_radix_integer(&clean, radix)?, base));
    }
    if !matches!(clean.as_bytes().first(), Some(b'0'..=b'9' | b'.')) {
        return None;
    }
    let value: f64 = clean.parse().ok()?;
    let base = if clean.contains(['e', 'E']) {
        if value.fract() == 0.0 {
            NumberBase::Decimal
        } else {
            NumberBase::Float
        }
    } else if clean.contains('.') {
        NumberBase::Float
    } else {
        NumberBase::Decimal
    };
    Some((value, base))
}

fn strip_digit_separators(digits: &str, radix: u32) -> Option<std::borrow::Cow<'_, str>> {
    let bytes = digits.as_bytes();
    let digit = |byte: u8| char::from(byte).to_digit(radix);
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == b'_'
            && (index == 0
                || digit(bytes[index - 1]).is_none()
                || bytes.get(index + 1).and_then(|&b| digit(b)).is_none())
        {
            return None;
        }
    }
    Some(if digits.contains('_') {
        std::borrow::Cow::Owned(digits.replace('_', ""))
    } else {
        std::borrow::Cow::Borrowed(digits)
    })
}

fn parse_radix_integer(digits: &str, radix: u32) -> Option<f64> {
    if digits.is_empty() {
        return None;
    }
    // Keep the 53 significand bits plus one round bit. Later bits determine ties.
    let mut head = 0_u64;
    let mut bits = 0_usize;
    let mut sticky = false;
    for digit in digits.chars() {
        let digit = digit.to_digit(radix)?;
        for shift in (0..radix.trailing_zeros()).rev() {
            let bit = u64::from((digit >> shift) & 1);
            if bits == 0 && bit == 0 {
                continue;
            }
            if bits < 54 {
                head = (head << 1) | bit;
            } else {
                sticky |= bit != 0;
            }
            bits += 1;
        }
    }
    #[expect(clippy::cast_precision_loss)]
    let value = if bits <= 53 {
        head as f64
    } else if bits > 1024 {
        f64::INFINITY
    } else {
        let round = head & 1 != 0 && (sticky || head & 2 != 0);
        let significand = (head >> 1) + u64::from(round);
        significand as f64 * 2_f64.powi(i32::try_from(bits - 53).ok()?)
    };
    Some(value)
}

fn read_literal<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, path: &str,
    positions: Option<&Positions>,
) -> napi::Result<Expression<'a>> {
    if let Some(decimal) = obj.get::<String>("bigint")? {
        if decimal.is_empty() || !decimal.bytes().all(|b| b.is_ascii_digit()) {
            return Err(napi::Error::from_reason(format!(
                "{path}.bigint: expected decimal digits"
            )));
        }
        let (raw, base) = read_bigint_raw(obj, span, &decimal, builder, positions, path)?;
        return Ok(Expression::new_big_int_literal(
            span,
            Str::from_str_in(canonical_bigint_decimal(&decimal), builder),
            raw,
            base,
            builder,
        ));
    }
    let regex_value: Unknown<'js> = obj.get_named_property("regex")?;
    if regex_value.get_type()? == ValueType::Object {
        let regex: Object<'js> = unsafe { regex_value.cast()? };
        let regex_path = format!("{path}.regex");
        let pattern_text = read_required_string(&regex, "pattern", &regex_path)?;
        let pattern = pattern_text.as_str();
        let flags = read_required_string(&regex, "flags", &regex_path)?;
        let mut regexp_flags = RegExpFlags::empty();
        for flag in flags.chars() {
            let bit = regex_flag(flag).ok_or_else(|| {
                napi::Error::from_reason(format!("{regex_path}.flags: unsupported flag `{flag}`"))
            })?;
            if regexp_flags.contains(bit) {
                return Err(napi::Error::from_reason(format!(
                    "{regex_path}.flags: duplicate flag `{flag}`"
                )));
            }
            regexp_flags.insert(bit);
        }
        if regexp_flags.contains(RegExpFlags::U | RegExpFlags::V) {
            return Err(napi::Error::from_reason(format!(
                "{regex_path}.flags: `u` and `v` are mutually exclusive"
            )));
        }
        if pattern.is_empty()
            || regex_pattern_end(pattern).is_some()
            || pattern.contains(is_line_terminator)
        {
            return Err(napi::Error::from_reason(format!(
                "{regex_path}.pattern: expected a nonempty literal pattern without unescaped delimiters or line terminators"
            )));
        }
        let raw = read_regex_raw(obj, span, pattern, regexp_flags, builder, positions, path)?;
        let regex = RegExp {
            pattern: RegExpPattern {
                text: Str::from_str_in(pattern, builder),
                // Oxc's public JavaScript parser serializes the pattern text without a parsed regex AST.
                pattern: None,
            },
            flags: regexp_flags,
        };
        return Ok(Expression::new_reg_exp_literal(span, regex, raw, builder));
    }
    if !matches!(
        regex_value.get_type()?,
        ValueType::Undefined | ValueType::Null
    ) {
        return Err(napi::Error::from_reason(format!(
            "{path}.regex: expected object, null, or undefined"
        )));
    }
    let value: Unknown<'js> = obj.get_named_property("value")?;
    match value.get_type()? {
        ValueType::Null => Ok(Expression::new_null_literal(span, builder)),
        ValueType::Boolean => Ok(Expression::new_boolean_literal(
            span,
            unsafe { value.cast()? },
            builder,
        )),
        ValueType::Number => {
            let value = unsafe { value.cast()? };
            let (raw, base) = read_numeric_raw(obj, span, value, builder, positions, path)?;
            Ok(Expression::new_numeric_literal(
                span, value, raw, base, builder,
            ))
        }
        ValueType::String => {
            let text: Utf16String = unsafe { value.cast()? };
            let mut js = JSStrBuilder::new_in(builder);
            js.push_utf16(&text);
            Ok(Expression::new_string_literal(
                span,
                js.into_js_str(),
                read_string_raw(obj, span, &text, builder, positions, path)?,
                builder,
            ))
        }
        actual => Err(napi::Error::from_reason(format!(
            "{path}.value: unsupported value type {actual:?}; BigInt literals require {path}.bigint as a decimal string"
        ))),
    }
}

fn is_line_terminator(ch: char) -> bool {
    matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}')
}

fn regex_flag(flag: char) -> Option<RegExpFlags> {
    Some(match flag {
        'g' => RegExpFlags::G,
        'i' => RegExpFlags::I,
        'm' => RegExpFlags::M,
        's' => RegExpFlags::S,
        'u' => RegExpFlags::U,
        'y' => RegExpFlags::Y,
        'd' => RegExpFlags::D,
        'v' => RegExpFlags::V,
        _ => return None,
    })
}

fn regex_pattern_end(text: &str) -> Option<usize> {
    let mut in_class = false;
    let mut chars = text.char_indices();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '\\' => {
                chars.next();
            }
            '[' => in_class = true,
            ']' => in_class = false,
            '/' if !in_class => return Some(index),
            _ => {}
        }
    }
    None
}

fn read_regex_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, pattern: &str, flags: RegExpFlags, builder: &AstBuilder<'a>,
    positions: Option<&Positions>, path: &str,
) -> napi::Result<Option<Str<'a>>> {
    let explicit = obj.get::<String>("raw")?;
    let source = positions
        .and_then(|positions| positions.source.get(span.start as usize..span.end as usize));
    let matches = |raw: &str| {
        let Some(text) = raw.strip_prefix('/') else {
            return false;
        };
        let Some(end) = regex_pattern_end(text) else {
            return false;
        };
        if &text[..end] != pattern || pattern.is_empty() {
            return false;
        }
        let mut found = RegExpFlags::empty();
        for flag in text[end + 1..].chars() {
            let Some(bit) = regex_flag(flag) else {
                return false;
            };
            if found.contains(bit) {
                return false;
            }
            found.insert(bit);
        }
        found == flags
    };
    if let Some(raw) = explicit.as_deref().or(source)
        && matches(raw)
    {
        return Ok(Some(Str::from_str_in(raw, builder)));
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid RegExp spelling or conflicts with regex metadata"
        )));
    }
    Ok(None)
}

fn is_source_space(ch: char) -> bool {
    is_line_terminator(ch)
        || matches!(
            ch,
            '\t' | '\u{000b}' | '\u{000c}' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
        )
}

fn read_comments<'js, 'a>(
    comments: Option<Array<'js>>, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    source: &str, hashbang_offsets: Option<(u32, u32)>, max_nodes: usize,
    context: &mut Context<'js>,
) -> napi::Result<ArenaVec<'a, Comment>> {
    let mut out = ArenaVec::new_in(builder);
    let Some(comments) = comments else {
        return Ok(out);
    };
    if usize::try_from(comments.len()).unwrap_or(usize::MAX) > max_nodes {
        return Err(napi::Error::from_reason(
            "$.comments: array exceeds node budget",
        ));
    }
    for index in 0..comments.len() {
        let path = format!("$.comments[{index}]");
        context.consume(max_nodes, &path)?;
        if !comments.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = comments
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{path}: missing element")))?;
        let obj = cast_object(value, &path)?;
        let offsets = read_utf16_offsets(&obj, &path)?;
        if Some(offsets) == hashbang_offsets {
            // Oxc's JavaScript output also reports the hashbang as a comment.
            continue;
        }
        if positions.is_none() {
            return Err(napi::Error::from_reason(format!(
                "{path}: sourceText is required for comments"
            )));
        }
        let span = byte_span(offsets, &path, positions)?;
        if span.start == span.end {
            return Err(napi::Error::from_reason(format!(
                "{path}: comment requires a source position"
            )));
        }
        let kind = match read_required_string(&obj, "type", &path)?.as_str() {
            "Line" => {
                let text = source
                    .get(span.start as usize..span.end as usize)
                    .unwrap_or_default();
                if text.starts_with("<!--") {
                    CommentKind::HtmlOpen
                } else if text.starts_with("-->") {
                    CommentKind::HtmlClose
                } else {
                    CommentKind::Line
                }
            }
            "Block" => {
                let text = source
                    .get(span.start as usize..span.end as usize)
                    .unwrap_or_default();
                if text.contains(is_line_terminator) {
                    CommentKind::MultiLineBlock
                } else {
                    CommentKind::SingleLineBlock
                }
            }
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{path}.type: expected Line or Block, got `{other}`"
                )));
            }
        };
        let text = source
            .get(span.start as usize..span.end as usize)
            .unwrap_or_default();
        let valid = match kind {
            CommentKind::Line => text.starts_with("//") && !text.contains(is_line_terminator),
            CommentKind::HtmlOpen => text.starts_with("<!--") && !text.contains(is_line_terminator),
            CommentKind::HtmlClose => text.starts_with("-->") && !text.contains(is_line_terminator),
            CommentKind::SingleLineBlock | CommentKind::MultiLineBlock => text
                .strip_prefix("/*")
                .and_then(|body| body.strip_suffix("*/"))
                .is_some_and(|body| !body.contains("*/")),
        };
        if !valid {
            return Err(napi::Error::from_reason(format!(
                "{path}: comment delimiters do not match sourceText"
            )));
        }
        let comment = Comment::new(span.start, span.end, kind);
        let value: Unknown<'js> = obj.get_named_property("value")?;
        if value.get_type()? != ValueType::Undefined {
            if value.get_type()? != ValueType::String {
                return Err(napi::Error::from_reason(format!(
                    "{path}.value: expected string"
                )));
            }
            let value: Utf16String = unsafe { value.cast()? };
            if !comment
                .content_span()
                .source_text(source)
                .encode_utf16()
                .eq(value.iter().copied())
            {
                return Err(napi::Error::from_reason(format!(
                    "{path}.value: conflicts with sourceText"
                )));
            }
        }
        out.push(comment);
    }
    out.sort_by_key(|comment| (comment.span.start, comment.span.end));
    let mut next_token = source.len();
    let mut previous_end = 0;
    for comment in &mut out {
        let start = comment.span.start as usize;
        let end = comment.span.end as usize;
        let gap = source
            .get(previous_end..start)
            .ok_or_else(|| napi::Error::from_reason("$.comments: overlapping comment spans"))?;
        let before = gap.trim_end_matches(is_source_space);
        let newline = (previous_end == 0 && before.is_empty())
            || gap[before.len()..].contains(is_line_terminator);
        comment.newlines.set(CommentNewlines::Leading, newline);
        comment.content = classify_comment(comment, source);
        comment.position = CommentPosition::Leading;
        previous_end = end;
    }
    let mut next_boundary = source.len();
    for index in (0..out.len()).rev() {
        let comment = &mut out[index];
        let start = comment.span.start as usize;
        let end = comment.span.end as usize;
        let next_gap = source
            .get(end..next_boundary)
            .ok_or_else(|| napi::Error::from_reason("$.comments: overlapping comment spans"))?;
        let after = next_gap.trim_start_matches(is_source_space);
        if !after.is_empty() {
            next_token = next_boundary - after.len();
        }
        comment.attached_to = next_token as u32;
        comment.newlines.set(
            CommentNewlines::Trailing,
            comment.is_line()
                || next_gap[..next_gap.len() - after.len()].contains(is_line_terminator),
        );
        next_boundary = start;
    }
    Ok(out)
}

// Semicolons and complete statements provide previous-token boundaries without a lexer.
fn attach_trailing_trivia(
    comments: &mut [Comment], source: &str, statement_ends: &HashSet<u32>,
    operand_ends: &HashSet<u32>, infix: &mut [(u32, u32, &'static str)],
) {
    infix.sort_unstable_by_key(|boundary| boundary.0);
    let mut group_start = 0;
    while group_start < comments.len() {
        let start = comments[group_start].span.start as usize;
        let before = source[..start].trim_end_matches(is_source_space);
        let mut group_end = group_start + 1;
        while group_end < comments.len()
            && source
                [comments[group_end - 1].span.end as usize..comments[group_end].span.start as usize]
                .chars()
                .all(|ch| is_source_space(ch) && !is_line_terminator(ch))
        {
            group_end += 1;
        }
        let last = &comments[group_end - 1];
        let at_line_end = last.newlines.contains(CommentNewlines::Trailing)
            || last.attached_to as usize == source.len();
        let anchor = before.len() as u32;
        let infix_start = infix.partition_point(|boundary| boundary.0 < anchor);
        let infix_trailing = infix[infix_start..]
            .iter()
            .take_while(|boundary| boundary.0 == anchor)
            .any(|&(_, right, operator)| {
                matches_infix_gap(
                    source,
                    &comments[group_end..],
                    last.attached_to,
                    right,
                    operator,
                )
            });
        let at_eof = last.attached_to as usize == source.len();
        let expression_boundary = operand_ends.contains(&anchor);
        let trailing_line = at_line_end && !comment_stays_leading(last);
        let group = &mut comments[group_start..group_end];
        let statement_boundary =
            before.ends_with(';') || (anchor != 0 && statement_ends.contains(&anchor));
        // The lexer handles pending comments individually when it sees the next token.
        if !source[before.len()..start].contains(is_line_terminator) {
            for comment in group {
                if (infix_trailing
                    || statement_boundary && at_eof
                    || (statement_boundary || expression_boundary) && trailing_line)
                    && !comment_stays_leading(comment)
                {
                    comment.position = CommentPosition::Trailing;
                    comment.attached_to = anchor;
                }
            }
        }
        group_start = group_end;
    }
}

fn matches_infix_gap(
    source: &str, following_comments: &[Comment], start: u32, right: u32, operator: &str,
) -> bool {
    let Some(after_operator) = source
        .get(start as usize..right as usize)
        .and_then(|gap| gap.strip_prefix(operator))
    else {
        return false;
    };
    let operator_end = right as usize - after_operator.len();
    let Some(next_comment) = following_comments.first().filter(|c| c.span.start < right) else {
        return after_operator.chars().all(is_source_space);
    };
    // If the operator is the last token before this run, its already computed
    // forward anchor skips the whole run and must be the right operand.
    next_comment.attached_to == right
        && source
            .get(operator_end..next_comment.span.start as usize)
            .is_some_and(|gap| gap.chars().all(is_source_space))
}

fn comment_stays_leading(comment: &Comment) -> bool {
    matches!(
        comment.content,
        CommentContent::Legal
            | CommentContent::JsdocLegal
            | CommentContent::PureNotApplied
            | CommentContent::NoSideEffectsNotApplied
            | CommentContent::PropertyKey,
    )
}

fn classify_comment(comment: &Comment, source: &str) -> CommentContent {
    let text = comment.content_span().source_text(source);
    let legal = text.contains("@license") || text.contains("@preserve");
    if text.starts_with('!') {
        return CommentContent::Legal;
    }
    if comment.is_block() && text.starts_with('*') {
        return if legal {
            CommentContent::JsdocLegal
        } else if text.bytes().all(|byte| byte == b'*') {
            CommentContent::None
        } else {
            CommentContent::Jsdoc
        };
    }
    let marker = text.trim_start_matches(|ch: char| ch.is_ascii_whitespace());
    if matches!(text.trim().strip_prefix(['@', '#']), Some("__KEY__")) {
        return CommentContent::PropertyKey;
    }
    if let Some(marker) = marker.strip_prefix(['@', '#']) {
        if marker.starts_with("__PURE__") {
            return CommentContent::PureNotApplied;
        }
        if marker.starts_with("__NO_SIDE_EFFECTS__") {
            return CommentContent::NoSideEffectsNotApplied;
        }
    }
    if marker.starts_with("@vite") {
        return CommentContent::Vite;
    }
    let bundler_directive = |prefix| {
        marker
            .strip_prefix(prefix)
            .and_then(|rest| rest.as_bytes().first())
            .is_some_and(u8::is_ascii_uppercase)
    };
    if bundler_directive("webpack") {
        return CommentContent::Webpack;
    }
    if bundler_directive("turbopack") {
        return CommentContent::Turbopack;
    }
    if ["v8 ignore", "c8 ignore", "node:coverage", "istanbul ignore"]
        .iter()
        .any(|prefix| marker.starts_with(prefix))
    {
        let file_level = ["v8 ignore file", "istanbul ignore file"]
            .iter()
            .any(|prefix| {
                marker
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.as_bytes().first().is_none_or(u8::is_ascii_whitespace))
            });
        return if file_level {
            CommentContent::CoverageIgnoreFile
        } else {
            CommentContent::CoverageIgnore
        };
    }
    if legal {
        CommentContent::Legal
    } else {
        CommentContent::None
    }
}

fn read_variable_declarator<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<VariableDeclarator<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "VariableDeclarator" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected VariableDeclarator"
            )));
        }
        let span = read_span(&obj, path, positions)?;
        let id_path = format!("{path}.id");
        let id_value: Unknown<'js> = obj.get_named_property("id")?;
        let id = read_binding_pattern(
            id_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &id_path,
        )?;
        let id_obj = cast_object(id_value, &id_path)?;
        let annotation = read_ts_annotation(
            id_obj.get_named_property("typeAnnotation")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{id_path}.typeAnnotation"),
        )?;
        let init: Unknown<'js> = obj.get_named_property("init")?;
        let init = match init.get_type()? {
            ValueType::Null | ValueType::Undefined => None,
            _ => Some(read_expression(
                init,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.init"),
            )?),
        };
        Ok(VariableDeclarator::new(
            span,
            id,
            annotation,
            init,
            obj.get::<bool>("definite")?.unwrap_or(false),
            builder,
        ))
    })();
    context.leave();
    result
}

fn read_ts_instantiation_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let expression = read_child_expression(
        obj,
        "expression",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    let type_arguments = read_type_arguments(
        obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        path,
    )?
    .ok_or_else(|| {
        napi::Error::from_reason(format!(
            "{path}.typeArguments: expected TSTypeParameterInstantiation"
        ))
    })?;
    Ok(Expression::new_ts_instantiation_expression(
        span,
        expression,
        type_arguments,
        builder,
    ))
}

fn read_this_expression<'a>(span: Span, builder: &AstBuilder<'a>) -> Expression<'a> {
    Expression::new_this_expression(span, builder)
}

fn read_super<'a>(span: Span, builder: &AstBuilder<'a>) -> Expression<'a> {
    Expression::new_super(span, builder)
}

fn read_binary_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = read_binary_operator(obj, path)?;
    let left = read_binary_left(
        obj, "left", builder, options, positions, context, depth, path,
    )?;
    let right = read_child_expression(
        obj, "right", builder, options, positions, context, depth, path,
    )?;
    Ok(match left {
        BinaryLeft::Expression(left) => {
            Expression::new_binary_expression(span, left, operator, right, builder)
        }
        BinaryLeft::Private(left) if operator == BinaryOperator::In => {
            Expression::new_private_in_expression(span, left, right, builder)
        }
        BinaryLeft::Private(_) => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: private name requires the in operator"
            )));
        }
    })
}

fn read_conditional_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let test = read_child_expression(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    let consequent = read_child_expression(
        obj,
        "consequent",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    let alternate = read_child_expression(
        obj,
        "alternate",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    Ok(Expression::new_conditional_expression(
        span, test, consequent, alternate, builder,
    ))
}

fn read_await_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let argument = read_child_expression(
        obj, "argument", builder, options, positions, context, depth, path,
    )?;
    Ok(Expression::new_await_expression(span, argument, builder))
}

fn read_parenthesized_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let expression = read_child_expression(
        obj,
        "expression",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    Ok(Expression::new_parenthesized_expression(
        span, expression, builder,
    ))
}

fn read_logical_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = read_logical_operator(obj, path)?;
    let left = read_child_expression(
        obj, "left", builder, options, positions, context, depth, path,
    )?;
    let right = read_child_expression(
        obj, "right", builder, options, positions, context, depth, path,
    )?;
    Ok(Expression::new_logical_expression(
        span, left, operator, right, builder,
    ))
}

fn read_unary_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = read_unary_operator(obj, path)?;
    let argument = read_child_expression(
        obj, "argument", builder, options, positions, context, depth, path,
    )?;
    Ok(Expression::new_unary_expression(
        span, operator, argument, builder,
    ))
}

fn read_yield_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let value: Unknown<'js> = obj.get_named_property("argument")?;
    let argument = match value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.argument"),
        )?),
    };
    let delegate = obj.get::<bool>("delegate")?.unwrap_or(false);
    Ok(Expression::new_yield_expression(
        span, delegate, argument, builder,
    ))
}

fn read_ts_array_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let element_type = read_ts_type(
        obj.get_named_property("elementType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.elementType"),
    )?;
    Ok(TSType::new_ts_array_type(span, element_type, builder))
}

fn read_ts_indexed_access_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let object_type = read_ts_type(
        obj.get_named_property("objectType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.objectType"),
    )?;
    let index_type = read_ts_type(
        obj.get_named_property("indexType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.indexType"),
    )?;
    Ok(TSType::new_ts_indexed_access_type(
        span,
        object_type,
        index_type,
        builder,
    ))
}

fn read_ts_infer_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let type_parameter = read_ts_type_parameter(
        obj.get_named_property("typeParameter")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.typeParameter"),
    )?;
    Ok(TSType::new_ts_infer_type(span, type_parameter, builder))
}

fn read_ts_conditional_type<'js, 'a>(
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

fn read_ts_parenthesized_type<'js, 'a>(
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

fn read_ts_union_type<'js, 'a>(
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

fn read_ts_intersection_type<'js, 'a>(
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

fn read_empty_statement<'a>(span: Span, builder: &AstBuilder<'a>) -> Statement<'a> {
    Statement::new_empty_statement(span, builder)
}

fn read_debugger_statement<'a>(span: Span, builder: &AstBuilder<'a>) -> Statement<'a> {
    Statement::new_debugger_statement(span, builder)
}

fn read_expression_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let expression = read_child_expression(
        obj,
        "expression",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    Ok(Statement::new_expression_statement(
        span, expression, builder,
    ))
}

fn read_return_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let argument = read_optional_expression_field(
        obj, "argument", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_return_statement(span, argument, builder))
}

fn read_throw_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let argument = read_child_expression(
        obj, "argument", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_throw_statement(span, argument, builder))
}

fn read_while_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let test = read_child_expression(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_while_statement(span, test, body, builder))
}

fn read_do_while_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    let test = read_child_expression(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_do_while_statement(span, body, test, builder))
}

fn read_with_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let object = read_child_expression(
        obj, "object", builder, options, positions, context, depth, path,
    )?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_with_statement(span, object, body, builder))
}

fn read_block_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let body = read_statement_array(
        obj.get_named_property("body")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.body"),
    )?;
    Ok(Statement::new_block_statement(span, body, builder))
}

fn read_if_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let test = read_child_expression(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    let consequent = read_required_statement_field(
        obj,
        "consequent",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    let value: Unknown<'js> = obj.get_named_property("alternate")?;
    let alternate = match value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_statement(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.alternate"),
        )?),
    };
    Ok(Statement::new_if_statement(
        span, test, consequent, alternate, builder,
    ))
}

fn read_labeled_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let label = read_label(obj, builder, positions, path)?
        .ok_or_else(|| napi::Error::from_reason(format!("{path}.label: required label")))?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_labeled_statement(span, label, body, builder))
}

fn read_break_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    path: &str,
) -> napi::Result<Statement<'a>> {
    let label = read_label(obj, builder, positions, path)?;
    Ok(Statement::new_break_statement(span, label, builder))
}

fn read_continue_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    path: &str,
) -> napi::Result<Statement<'a>> {
    let label = read_label(obj, builder, positions, path)?;
    Ok(Statement::new_continue_statement(span, label, builder))
}

fn read_leaf_type<'a>(kind: &str, span: Span, builder: &AstBuilder<'a>) -> Option<TSType<'a>> {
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
