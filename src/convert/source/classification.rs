#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn classify_comment(comment: &Comment, source: &str) -> CommentContent {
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
