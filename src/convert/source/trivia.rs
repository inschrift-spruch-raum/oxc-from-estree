#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn attach_trailing_trivia(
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

pub(in crate::convert) fn matches_infix_gap(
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
