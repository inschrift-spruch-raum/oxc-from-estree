#[allow(unused_imports)]
use super::prelude::*;
#[allow(unused_imports)]
use super::*;

/// Convert the ESTree `Program` object from Oxc 0.164.0 into an arena-allocated Oxc AST.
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
    // `Program::new` reserves `NodeId::ROOT`; this fresh counter assigns unique IDs
    // to its children and is copied into `Program::next_node_id` at construction.
    let builder = AstBuilder::new_fresh(arena);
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
