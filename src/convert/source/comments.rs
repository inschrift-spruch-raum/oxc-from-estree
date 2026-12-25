#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_hashbang<'js, 'a>(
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

pub(in crate::convert) fn read_comments<'js, 'a>(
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
        // Comments carry an optional owning NodeId; `Comment::new` leaves it unset.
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

pub(in crate::convert) fn comment_stays_leading(comment: &Comment) -> bool {
    matches!(
        comment.content,
        CommentContent::Legal
            | CommentContent::JsdocLegal
            | CommentContent::PureNotApplied
            | CommentContent::NoSideEffectsNotApplied
            | CommentContent::PropertyKey,
    )
}
