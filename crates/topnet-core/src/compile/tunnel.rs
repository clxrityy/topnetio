//! Cloudflare Tunnel artifacts: ingress rules, DNS records and redirects.
//!
//! These stay on the machine running topnet and are sent to the Cloudflare API.
//! One tunnel serves every project on a host, so its rules are built from all
//! of them together.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::model::{Project, RouteTarget, service_alias};

/// One routing rule, before ordering.
struct Rule<'a> {
    hostname: &'a str,
    path: Option<&'a str>,
    service: String,
    https: bool,
}

/// The tunnel's ingress configuration, in the shape Cloudflare's tunnel
/// configuration API takes.
///
/// Rules are grouped by hostname. Within a hostname, rules with a path come
/// first, longest path first, so the most specific prefix wins; cloudflared
/// uses the first rule that matches. The list ends with a catch-all 404.
pub(crate) fn ingress(projects: &[&Project]) -> String {
    let mut rules: Vec<Rule<'_>> = Vec::new();
    for project in projects {
        for service in project.services.values() {
            for route in &service.routes {
                let RouteTarget::Port { number, scheme, .. } = &route.target else {
                    continue;
                };
                let alias = service_alias(&project.name, &service.name);
                rules.push(Rule {
                    hostname: &route.hostname,
                    path: route.path.as_deref(),
                    service: format!("{scheme}://{alias}:{number}"),
                    https: scheme == "https",
                });
            }
        }
    }
    rules.sort_by(|a, b| {
        a.hostname
            .cmp(b.hostname)
            .then_with(|| match (a.path, b.path) {
                (Some(x), Some(y)) => y.len().cmp(&x.len()).then_with(|| x.cmp(y)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
    });

    let mut out: Vec<Value> = rules
        .into_iter()
        .map(|rule| {
            let mut value = json!({ "hostname": rule.hostname, "service": rule.service });
            if let Some(path) = rule.path {
                value["path"] = json!(path_regex(path));
            }
            if rule.https {
                // The hop from cloudflared to the service stays on the host's
                // Docker network; the service's own certificate is not for
                // its alias, so it cannot be verified.
                value["originRequest"] = json!({ "noTLSVerify": true });
            }
            value
        })
        .collect();
    out.push(json!({ "service": "http_status:404" }));
    pretty(&json!({ "ingress": out }))
}

/// The DNS records the tunnel needs: one proxied CNAME per hostname, including
/// hostnames that only redirect. The zone and target are filled in at apply.
pub(crate) fn dns(host: &str, projects: &[&Project]) -> String {
    let hostnames: BTreeSet<&str> = projects
        .iter()
        .flat_map(|p| p.services.values())
        .flat_map(|s| s.routes.iter())
        .map(|r| r.hostname.as_str())
        .collect();
    let records: Vec<Value> = hostnames
        .into_iter()
        .map(|hostname| {
            json!({
                "hostname": hostname,
                "type": "CNAME",
                "proxied": true,
                "comment": format!("topnet:{host}"),
            })
        })
        .collect();
    pretty(&json!({ "records": records }))
}

/// Redirect routes, served by Cloudflare rather than the host.
pub(crate) fn redirects(projects: &[&Project]) -> String {
    let mut redirects: Vec<Value> = Vec::new();
    for route in projects
        .iter()
        .flat_map(|p| p.services.values())
        .flat_map(|s| s.routes.iter())
    {
        let RouteTarget::Redirect(to) = &route.target else {
            continue;
        };
        let mut value = json!({ "hostname": route.hostname, "to": to, "status": 301 });
        if let Some(path) = &route.path {
            value["path"] = json!(path);
        }
        redirects.push(value);
    }
    redirects.sort_by(|a, b| {
        (a["hostname"].as_str(), a["path"].as_str())
            .cmp(&(b["hostname"].as_str(), b["path"].as_str()))
    });
    pretty(&json!({ "redirects": redirects }))
}

/// Turns a path prefix into the regex cloudflared matches paths against.
/// `/ws` matches `/ws` and `/ws/...` but not `/wsx`; a prefix ending in `/`
/// matches everything below it.
fn path_regex(prefix: &str) -> String {
    let mut regex = String::from("^");
    for c in prefix.chars() {
        if r"\.+*?()|[]{}^$".contains(c) {
            regex.push('\\');
        }
        regex.push(c);
    }
    if !prefix.ends_with('/') {
        regex.push_str("(/|$)");
    }
    regex
}

fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("JSON values always serialize");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::path_regex;
    use crate::compile::tests::{file, render};

    #[test]
    fn converts_path_prefixes_to_anchored_regexes() {
        assert_eq!(path_regex("/ws"), "^/ws(/|$)");
        assert_eq!(path_regex("/docs/"), "^/docs/");
        assert_eq!(path_regex("/v1.0/a+b"), r"^/v1\.0/a\+b(/|$)");
        assert_eq!(path_regex("/(x)"), r"^/\(x\)(/|$)");
    }

    const APP: &str = r#"
project = "app"
host = "vps1"

[services.web]
image = "docker.io/library/nginx:1.27"
ports = { http = { port = 8080, scheme = "http" } }
routes = [
  { hostname = "b.example.com" },
  { hostname = "a.example.com" },
  { hostname = "www.a.example.com", redirect = "https://a.example.com" },
]

[services.api]
image = "docker.io/library/nginx:1.27"
ports = { tls = { port = 8443, scheme = "https" } }
routes = [
  { hostname = "a.example.com", path = "/api" },
  { hostname = "a.example.com", path = "/api/v2" },
]
"#;

    #[test]
    fn orders_rules_most_specific_first() {
        let rendered = render(&[("app.toml", APP)]);
        let ingress: Value =
            serde_json::from_str(file(&rendered, "_tunnel/ingress.json")).expect("json");
        let rules: Vec<(String, String, String)> = ingress["ingress"]
            .as_array()
            .expect("array")
            .iter()
            .map(|r| {
                let s = |k: &str| r[k].as_str().unwrap_or("").to_owned();
                (s("hostname"), s("path"), s("service"))
            })
            .collect();
        let expected = [
            ("a.example.com", "^/api/v2(/|$)", "https://app--api:8443"),
            ("a.example.com", "^/api(/|$)", "https://app--api:8443"),
            ("a.example.com", "", "http://app--web:8080"),
            ("b.example.com", "", "http://app--web:8080"),
            ("", "", "http_status:404"),
        ];
        let expected: Vec<(String, String, String)> = expected
            .iter()
            .map(|(a, b, c)| ((*a).to_owned(), (*b).to_owned(), (*c).to_owned()))
            .collect();
        assert_eq!(rules, expected);
        assert_eq!(ingress["ingress"][0]["originRequest"]["noTLSVerify"], true);
        assert!(ingress["ingress"][2].get("originRequest").is_none());
    }

    #[test]
    fn redirects_get_dns_but_no_ingress_rule() {
        let rendered = render(&[("app.toml", APP)]);
        let ingress = file(&rendered, "_tunnel/ingress.json");
        assert!(!ingress.contains("www.a.example.com"), "{ingress}");

        let dns: Value = serde_json::from_str(file(&rendered, "_tunnel/dns.json")).expect("json");
        let hostnames: Vec<&str> = dns["records"]
            .as_array()
            .expect("array")
            .iter()
            .map(|r| r["hostname"].as_str().expect("hostname"))
            .collect();
        assert_eq!(
            hostnames,
            ["a.example.com", "b.example.com", "www.a.example.com"]
        );
        assert_eq!(dns["records"][0]["comment"], "topnet:vps1");
        assert_eq!(dns["records"][0]["proxied"], true);

        let redirects: Value =
            serde_json::from_str(file(&rendered, "_tunnel/redirects.json")).expect("json");
        assert_eq!(
            redirects["redirects"],
            serde_json::json!([{ "hostname": "www.a.example.com", "to": "https://a.example.com", "status": 301 }])
        );
    }
}
