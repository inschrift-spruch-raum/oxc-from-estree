use oxc_span::SourceType;

/// Language mode and traversal limits for an Oxc 0.164.0 `ESTree` program.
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
