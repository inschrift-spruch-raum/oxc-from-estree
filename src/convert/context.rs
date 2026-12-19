#[allow(unused_imports)]
use super::prelude::*;
#[allow(unused_imports)]
use super::*;

pub(super) struct Context<'js> {
    pub(super) env: &'js Env,
    pub(super) nodes: usize,
    pub(super) active: Vec<Unknown<'js>>,
    pub(super) pure_starts: HashSet<u32>,
    pub(super) no_side_effects_starts: HashSet<u32>,
    pub(super) trivia_candidates: HashSet<u32>,
    pub(super) statement_ends: HashSet<u32>,
    pub(super) operand_ends: HashSet<u32>,
    pub(super) infix_boundaries: Vec<(u32, u32, &'static str)>,
}

impl<'js> Context<'js> {
    pub(super) fn record_operand_end(&mut self, span: Span) {
        if !span.is_empty() && self.trivia_candidates.contains(&span.end) {
            self.operand_ends.insert(span.end);
        }
    }

    pub(super) fn record_infix_boundary(
        &mut self, left: Span, right: Span, operator: &'static str,
    ) {
        if !left.is_empty()
            && !right.is_empty()
            && left.end < right.start
            && self.trivia_candidates.contains(&left.end)
        {
            self.infix_boundaries
                .push((left.end, right.start, operator));
        }
    }

    pub(super) fn enter(
        &mut self, value: Unknown<'js>, max_nodes: usize, path: &str,
    ) -> napi::Result<()> {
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
    pub(super) fn leave(&mut self) {
        self.active.pop();
    }
    pub(super) fn consume(&mut self, max_nodes: usize, path: &str) -> napi::Result<()> {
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
