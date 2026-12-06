//! `${service.port.field}` references inside env values.
//!
//! A reference names a port of a service in the same project and one of three
//! fields. Services are reached by their alias `<project>--<service>`, which is
//! unique across the estate; the bare service name is not, because routed
//! services from every project share the tunnel's network.
//!
//! | Field  | Resolves to                          | Example (project `app`, `nats.client`, scheme `nats`, port 4222) |
//! |--------|--------------------------------------|------------------------------------------------------------------|
//! | `url`  | `{scheme}://{project}--{svc}:{port}` | `nats://app--nats:4222`                                          |
//! | `host` | `{project}--{svc}`                   | `app--nats`                                                      |
//! | `port` | `{port}`                             | `4222`                                                           |
//!
//! Write `$$` for a literal `$`; any other `$` is an error.

use std::fmt;

/// One piece of a parsed env value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    /// Text copied as is (with `$$` already turned into `$`).
    Literal(String),
    /// A `${service.port.field}` reference.
    Ref(Reference),
}

/// A parsed `${service.port.field}` reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The service name.
    pub service: String,
    /// The port name on that service.
    pub port: String,
    /// Which part of the address to substitute.
    pub field: Field,
}

/// The part of a service address a reference resolves to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// `{scheme}://{project}--{service}:{port}`.
    Url,
    /// The service's alias, `<project>--<service>`, used as its hostname.
    Host,
    /// The port number.
    Port,
}

impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let field = match self.field {
            Field::Url => "url",
            Field::Host => "host",
            Field::Port => "port",
        };
        write!(f, "${{{}.{}.{field}}}", self.service, self.port)
    }
}

/// Splits `input` into literal text and references.
pub fn parse(input: &str) -> Result<Vec<Segment>, String> {
    let mut segments = Vec::new();
    let mut literal = String::new();
    let mut rest = input;

    while let Some(dollar) = rest.find('$') {
        literal.push_str(&rest[..dollar]);
        let after = &rest[dollar + 1..];
        if let Some(tail) = after.strip_prefix('$') {
            literal.push('$');
            rest = tail;
        } else if let Some(body) = after.strip_prefix('{') {
            let Some(end) = body.find('}') else {
                return Err(
                    "unterminated `${`: close it with `}`, or write `$$` for a literal `$`"
                        .to_owned(),
                );
            };
            let reference = parse_reference(&body[..end])?;
            if !literal.is_empty() {
                segments.push(Segment::Literal(std::mem::take(&mut literal)));
            }
            segments.push(Segment::Ref(reference));
            rest = &body[end + 1..];
        } else {
            return Err(
                "a `$` must start a `${service.port.field}` reference; write `$$` for a literal `$`"
                    .to_owned(),
            );
        }
    }
    literal.push_str(rest);
    if !literal.is_empty() {
        segments.push(Segment::Literal(literal));
    }
    Ok(segments)
}

fn parse_reference(inner: &str) -> Result<Reference, String> {
    let malformed = || {
        format!(
            "`${{{inner}}}` should have the form `${{service.port.field}}`, like `${{nats.client.url}}`"
        )
    };
    let parts: Vec<&str> = inner.split('.').collect();
    let [service, port, field] = parts.as_slice() else {
        return Err(malformed());
    };
    if service.is_empty() || port.is_empty() {
        return Err(malformed());
    }
    let field = match *field {
        "url" => Field::Url,
        "host" => Field::Host,
        "port" => Field::Port,
        other => {
            return Err(format!(
                "unknown field `{other}` in `${{{inner}}}`; use `url`, `host` or `port`"
            ));
        }
    };
    Ok(Reference {
        service: (*service).to_owned(),
        port: (*port).to_owned(),
        field,
    })
}

#[cfg(test)]
mod tests {
    use super::{Field, Reference, Segment, parse};

    fn reference(service: &str, port: &str, field: Field) -> Segment {
        Segment::Ref(Reference {
            service: service.to_owned(),
            port: port.to_owned(),
            field,
        })
    }

    #[test]
    fn plain_text_is_one_literal() {
        assert_eq!(parse("hello").unwrap(), [Segment::Literal("hello".into())]);
        assert_eq!(parse("").unwrap(), []);
    }

    #[test]
    fn parses_each_field() {
        assert_eq!(
            parse("${nats.client.url}").unwrap(),
            [reference("nats", "client", Field::Url)]
        );
        assert_eq!(
            parse("http://${web.http.host}:${web.http.port}/x").unwrap(),
            [
                Segment::Literal("http://".into()),
                reference("web", "http", Field::Host),
                Segment::Literal(":".into()),
                reference("web", "http", Field::Port),
                Segment::Literal("/x".into()),
            ]
        );
    }

    #[test]
    fn double_dollar_is_a_literal_dollar() {
        assert_eq!(
            parse("$$5 and $$$$").unwrap(),
            [Segment::Literal("$5 and $$".into())]
        );
    }

    #[test]
    fn rejects_bad_syntax() {
        assert!(
            parse("${nats.client.url")
                .unwrap_err()
                .contains("unterminated")
        );
        assert!(parse("cost: $5").unwrap_err().contains("`$$`"));
        assert!(
            parse("${nats.client}")
                .unwrap_err()
                .contains("service.port.field")
        );
        assert!(
            parse("${.client.url}")
                .unwrap_err()
                .contains("service.port.field")
        );
        assert!(
            parse("${nats.client.addr}")
                .unwrap_err()
                .contains("unknown field `addr`")
        );
    }

    #[test]
    fn displays_the_reference() {
        let Segment::Ref(r) = reference("nats", "client", Field::Url) else {
            unreachable!()
        };
        assert_eq!(r.to_string(), "${nats.client.url}");
    }
}
