//! A small, deterministic YAML writer for the files topnet generates.
//!
//! Every string is written double-quoted with JSON escaping, which is also valid
//! YAML, so no value can be misread as a number, boolean, null, anchor or
//! comment (`"no"`, `"1.10"` and `"*x"` stay strings). Map keys keep insertion
//! order and are written plain when they are unambiguous identifiers.

use std::fmt::Write as _;

/// A YAML value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// A string, always quoted.
    Str(String),
    /// An integer.
    Int(i64),
    /// A boolean.
    Bool(bool),
    /// A sequence.
    Seq(Vec<Node>),
    /// A mapping, in insertion order.
    Map(Vec<(String, Node)>),
}

impl Node {
    /// A string node.
    pub fn str(s: impl Into<String>) -> Self {
        Self::Str(s.into())
    }

    /// An empty mapping, to fill with [`Node::insert`].
    pub fn map() -> Self {
        Self::Map(Vec::new())
    }

    /// Appends `key: value` to a mapping. Panics if `self` is not a mapping.
    pub fn insert(&mut self, key: impl Into<String>, value: Node) {
        match self {
            Self::Map(entries) => entries.push((key.into(), value)),
            other => panic!("insert into a non-map node: {other:?}"),
        }
    }

    /// Builder form of [`Node::insert`].
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, value: Node) -> Self {
        self.insert(key, value);
        self
    }

    fn is_block(&self) -> bool {
        match self {
            Self::Seq(items) => !items.is_empty(),
            Self::Map(entries) => !entries.is_empty(),
            _ => false,
        }
    }
}

/// Writes `node` as a YAML document. The top level should be a mapping.
pub fn to_string(node: &Node) -> String {
    let mut out = String::new();
    write_block(node, 0, &mut out);
    out
}

fn write_block(node: &Node, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match node {
        Node::Map(entries) if !entries.is_empty() => {
            for (key, value) in entries {
                let key = key_text(key);
                if value.is_block() {
                    let _ = writeln!(out, "{pad}{key}:");
                    // Sequences under a key are indented like mappings, which
                    // reads better than YAML's compact form.
                    write_block(value, indent + 2, out);
                } else {
                    let _ = writeln!(out, "{pad}{key}: {}", inline(value));
                }
            }
        }
        Node::Seq(items) if !items.is_empty() => {
            for item in items {
                if item.is_block() {
                    // Write the item one level deeper, then put the dash in
                    // place of the first line's extra indentation.
                    let mut nested = String::new();
                    write_block(item, indent + 2, &mut nested);
                    let rest = &nested[indent + 2..];
                    let _ = write!(out, "{pad}- {rest}");
                } else {
                    let _ = writeln!(out, "{pad}- {}", inline(item));
                }
            }
        }
        scalar => {
            let _ = writeln!(out, "{pad}{}", inline(scalar));
        }
    }
}

/// A scalar or an empty collection on one line.
fn inline(node: &Node) -> String {
    match node {
        Node::Str(s) => quote(s),
        Node::Int(n) => n.to_string(),
        Node::Bool(b) => b.to_string(),
        Node::Seq(_) => "[]".to_owned(),
        Node::Map(_) => "{}".to_owned(),
    }
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).expect("strings always serialize")
}

fn key_text(key: &str) -> String {
    const RESERVED: &[&str] = &[
        "true", "false", "null", "yes", "no", "on", "off", "y", "n", "~",
    ];
    let plain = key
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && !RESERVED.contains(&key.to_ascii_lowercase().as_str());
    if plain { key.to_owned() } else { quote(key) }
}

#[cfg(test)]
mod tests {
    use super::{Node, to_string};

    #[test]
    fn writes_nested_maps_and_sequences() {
        let doc = Node::map().with("name", Node::str("demo")).with(
            "services",
            Node::map().with(
                "web",
                Node::map()
                    .with(
                        "command",
                        Node::Seq(vec![Node::str("--port"), Node::str("8080")]),
                    )
                    .with(
                        "env_file",
                        Node::Seq(vec![
                            Node::map()
                                .with("path", Node::str("secrets/web.env"))
                                .with("format", Node::str("raw")),
                        ]),
                    )
                    .with("read_only", Node::Bool(true))
                    .with("replicas", Node::Int(1)),
            ),
        );
        assert_eq!(
            to_string(&doc),
            r#"name: "demo"
services:
  web:
    command:
      - "--port"
      - "8080"
    env_file:
      - path: "secrets/web.env"
        format: "raw"
    read_only: true
    replicas: 1
"#
        );
    }

    #[test]
    fn writes_empty_collections_inline() {
        let doc = Node::map()
            .with("volumes", Node::map().with("data", Node::map()))
            .with("cap_add", Node::Seq(vec![]));
        assert_eq!(to_string(&doc), "volumes:\n  data: {}\ncap_add: []\n");
    }

    #[test]
    fn quotes_every_string_value_and_ambiguous_keys() {
        let doc = Node::map()
            .with("a", Node::str("no"))
            .with("b", Node::str("1.10"))
            .with("c", Node::str("*anchor # not a comment"))
            .with("d", Node::str("line\nbreak \"quoted\""))
            .with("on", Node::str("x"))
            .with("8080", Node::str("x"))
            .with("io.topnet.project", Node::str("x"))
            .with("has space", Node::str("x"));
        assert_eq!(
            to_string(&doc),
            r#"a: "no"
b: "1.10"
c: "*anchor # not a comment"
d: "line\nbreak \"quoted\""
"on": "x"
"8080": "x"
io.topnet.project: "x"
"has space": "x"
"#
        );
    }

    #[test]
    fn writes_sequences_of_sequences() {
        let doc = Node::map().with(
            "matrix",
            Node::Seq(vec![Node::Seq(vec![Node::Int(1), Node::Int(2)])]),
        );
        assert_eq!(to_string(&doc), "matrix:\n  - - 1\n    - 2\n");
    }
}
