//! Source spans and byte/line positions.

/// Byte range in the source plus its 1-based start position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: u32,
    pub column: u32,
}

impl Span {
    pub const fn new(start: usize, end: usize, line: u32, column: u32) -> Self {
        Self {
            start,
            end,
            line,
            column,
        }
    }
}

/// Pre-computed line starts for fast span creation.
#[derive(Clone, Debug)]
pub(crate) struct SourceMap {
    line_starts: Vec<usize>,
    len: usize,
}

impl SourceMap {
    pub(crate) fn new(source: &str) -> Self {
        let mut line_starts = vec![0];
        for (index, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(index + 1);
            }
        }
        Self {
            line_starts,
            len: source.len(),
        }
    }

    pub(crate) fn span(&self, start: usize, end: usize) -> Span {
        let start = start.min(self.len);
        let end = end.min(self.len).max(start);
        let line_index = self
            .line_starts
            .partition_point(|line_start| *line_start <= start)
            .saturating_sub(1);
        let line_start = self.line_starts.get(line_index).copied().unwrap_or(0);
        Span {
            start,
            end,
            line: line_index as u32 + 1,
            column: (start.saturating_sub(line_start)) as u32 + 1,
        }
    }
}
