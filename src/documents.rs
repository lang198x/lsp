use std::collections::HashMap;

#[derive(Debug)]
pub struct Lines {
    starts: Vec<usize>,
    text: String,
}
impl Lines {
    pub fn new(text: String) -> Self {
        let mut starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' || (b == b'\r' && text.as_bytes().get(i + 1) != Some(&b'\n')) {
                starts.push(i + 1)
            }
        }
        Self { starts, text }
    }
    fn line(&self, i: usize) -> Option<&str> {
        let start = *self.starts.get(i)?;
        let end = self.starts.get(i + 1).copied().unwrap_or(self.text.len());
        Some(self.text[start..end].trim_end_matches(['\r', '\n']))
    }
    pub fn position(&self, byte: usize) -> Option<(usize, usize)> {
        let i = self.starts.partition_point(|x| *x <= byte) - 1;
        Some((
            i,
            self.line(i)?
                .get(..byte - self.starts[i])?
                .encode_utf16()
                .count(),
        ))
    }
    pub fn byte(&self, i: usize, units: usize) -> Option<usize> {
        let line = self.line(i)?;
        let mut remaining = units;
        for (offset, c) in line.char_indices() {
            if remaining == 0 {
                return Some(self.starts[i] + offset);
            }
            remaining = remaining.checked_sub(c.len_utf16())?;
        }
        (remaining == 0).then_some(self.starts[i] + line.len())
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}

pub struct Document {
    pub lines: Lines,
    pub language: String,
    pub version: i64,
    pub revision: u64,
    pub analysis: Option<lang198x_analysis::OutlineAnalysis>,
}
impl Document {
    pub fn source<'a>(&'a self, uri: &'a str) -> lang198x_analysis::Source<'a> {
        lang198x_analysis::Source {
            uri,
            text: self.lines.text(),
            language: &self.language,
            revision: self.revision,
        }
    }
}
#[derive(Default)]
pub struct Documents {
    pub open: HashMap<String, Document>,
    next: u64,
}
impl Documents {
    pub fn update(
        &mut self,
        uri: &str,
        text: String,
        language: Option<&str>,
        version: i64,
    ) -> bool {
        let language = match language {
            Some(l) => l.to_owned(),
            None => match self.open.get(uri) {
                Some(d) if d.version < version => d.language.clone(),
                _ => return false,
            },
        };
        self.next += 1;
        self.open.insert(
            uri.into(),
            Document {
                lines: Lines::new(text),
                language,
                version,
                revision: self.next,
                analysis: None,
            },
        );
        true
    }
    pub fn invalidate(&mut self) {
        for d in self.open.values_mut() {
            self.next += 1;
            d.revision = self.next;
            d.analysis = None;
        }
    }
    pub fn current(&self, uri: &str, revision: u64) -> bool {
        self.open.get(uri).is_some_and(|d| d.revision == revision)
    }
}

#[test]
fn positions() {
    for text in ["", "a\r\n\nÉ🦀\n", "\rA\rB", "é🦀"] {
        let lines = Lines::new(text.into());
        for i in 0..=text.len() {
            let p = lines.position(i);
            if text.is_char_boundary(i)
                && !(i > 0 && text.as_bytes()[i - 1] == 13 && text.as_bytes().get(i) == Some(&10))
            {
                let (row, col) = p.unwrap();
                assert_eq!(lines.byte(row, col), Some(i))
            } else {
                assert_eq!(p, None)
            }
        }
    }
    let l = Lines::new("é🦀".into());
    assert_eq!(l.position(6), Some((0, 3)));
    assert_eq!(l.byte(0, 2), None);
    assert_eq!(l.byte(1, 0), None);
    assert_eq!(l.position(7), None);
}
#[test]
fn late_results() {
    let mut ds = Documents::default();
    ds.update("x", "".into(), Some("amos"), 1);
    let a = ds.open["x"].revision;
    assert!(ds.update("x", "b".into(), None, 2));
    assert!(!ds.current("x", a));
    assert!(!ds.update("x", "".into(), None, 1));
    let b = ds.open["x"].revision;
    ds.open.remove("x");
    assert!(!ds.current("x", b));
    ds.update("x", "".into(), Some("amos"), 2);
    assert!(!ds.current("x", b));
    let c = ds.open["x"].revision;
    ds.invalidate();
    assert!(!ds.current("x", c));
}
