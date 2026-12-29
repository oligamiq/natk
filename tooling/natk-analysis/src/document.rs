use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16,
    Utf32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Clone, Debug)]
pub struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let mut starts = vec![0];
        // LSP recognizes LF, CRLF and lone CR; record CRLF as a single break.
        starts.extend(text.as_bytes().iter().enumerate().filter_map(|(i, &b)| {
            (b == b'\n' || (b == b'\r' && text.as_bytes().get(i + 1) != Some(&b'\n')))
                .then_some(i + 1)
        }));
        Self { starts }
    }
    fn bounds(&self, text: &str, line: usize) -> Option<(usize, usize)> {
        let start = *self.starts.get(line)?;
        let mut end = self.starts.get(line + 1).copied().unwrap_or(text.len());
        if end > start && text.as_bytes()[end - 1] == b'\n' {
            end -= 1;
        }
        if end > start && text.as_bytes()[end - 1] == b'\r' {
            end -= 1;
        }
        Some((start, end))
    }
    pub fn offset(&self, text: &str, pos: Position, encoding: Encoding) -> Option<usize> {
        let (start, end) = self.bounds(text, pos.line as usize)?;
        let line = text.get(start..end)?;
        let col = pos.character as usize;
        if encoding == Encoding::Utf8 {
            let offset = col.min(line.len());
            return line.is_char_boundary(offset).then_some(start + offset);
        }
        let mut count = 0;
        for (i, ch) in line.char_indices() {
            if count == col {
                return Some(start + i);
            }
            count += match encoding {
                Encoding::Utf16 => ch.len_utf16(),
                Encoding::Utf32 => 1,
                Encoding::Utf8 => unreachable!(),
            };
            if count > col {
                return None;
            }
        }
        Some(end)
    }
    pub fn position(&self, text: &str, offset: usize, encoding: Encoding) -> Option<Position> {
        if offset > text.len() || !text.is_char_boundary(offset) {
            return None;
        }
        let line = self.starts.partition_point(|&s| s <= offset) - 1;
        let (start, end) = self.bounds(text, line)?;
        let prefix = text.get(start..offset.min(end))?;
        let character = match encoding {
            Encoding::Utf8 => prefix.len(),
            Encoding::Utf16 => prefix.encode_utf16().count(),
            Encoding::Utf32 => prefix.chars().count(),
        };
        Some(Position {
            line: line.try_into().ok()?,
            character: character.try_into().ok()?,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Change {
    pub range: Option<(Position, Position)>,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Document {
    version: i32,
    text: Arc<str>,
    lines: LineIndex,
}
impl Document {
    pub fn new(version: i32, text: Arc<str>) -> Self {
        let lines = LineIndex::new(&text);
        Self {
            version,
            text,
            lines,
        }
    }
    pub fn version(&self) -> i32 {
        self.version
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn shared_text(&self) -> Arc<str> {
        Arc::clone(&self.text)
    }
    pub fn lines(&self) -> &LineIndex {
        &self.lines
    }
    /// Apply all changes transactionally, in the order supplied by LSP.
    pub fn apply(&mut self, version: i32, changes: &[Change], encoding: Encoding) -> bool {
        if version <= self.version {
            return false;
        }
        // In incremental edits only the changed document is copied once.
        if let [Change { range: None, text }] = changes {
            self.text = Arc::from(text.as_str());
            self.lines = LineIndex::new(&self.text);
            self.version = version;
            return true;
        }
        let mut text = self.text.to_string();
        let mut idx = self.lines.clone();
        for change in changes {
            if let Some((a, b)) = change.range {
                let Some(a) = idx.offset(&text, a, encoding) else {
                    return false;
                };
                let Some(b) = idx.offset(&text, b, encoding) else {
                    return false;
                };
                if a > b {
                    return false;
                }
                text.replace_range(a..b, &change.text);
            } else {
                text.clear();
                text.push_str(&change.text)
            }
            idx = LineIndex::new(&text);
        }
        self.text = Arc::from(text);
        self.lines = idx;
        self.version = version;
        true
    }
}
