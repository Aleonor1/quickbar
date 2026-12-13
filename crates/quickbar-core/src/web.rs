//! Web search and direct URL opening.

use crate::item::{Action, Kind, ResultItem};
use crate::matcher::{Match, Query, Tier};
use crate::provider::{Candidate, Provider, BY_ID};

/// Extensions that make a dotted word a file name, not an address.
const FILE_EXTENSIONS: [&str; 73] = [
    "txt", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "png", "jpg", "jpeg", "gif", "zip",
    "exe", "md", "json", "csv", "html", "htm", "xml", "css", "js", "mjs", "ts", "tsx", "jsx", "py",
    "java", "cs", "go", "rb", "php", "sql", "bat", "cmd", "ps1", "log", "ini", "cfg", "conf",
    "toml", "yaml", "yml", "svg", "webp", "bmp", "ico", "tif", "tiff", "heic", "mp3", "wav",
    "flac", "ogg", "m4a", "mp4", "mov", "avi", "mkv", "webm", "iso", "msi", "dll", "lnk", "7z",
    "rar", "tar", "gz", "rtf", "odt", "ods", "epub", "psd",
];

/// The search URL for `query`: every `{query}` in `template` becomes the
/// query as percent-encoded UTF-8 (a space is `%20`).
pub fn search_url(template: &str, query: &str) -> String {
    let mut encoded = String::new();
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    template.replace("{query}", &encoded)
}

/// The address `text` stands for: an `http(s)://` address as typed, or a
/// single word that looks like a host (`github.com`) with `https://` in
/// front. `None` for anything else.
pub fn as_url(text: &str) -> Option<String> {
    if text.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        return (!rest.is_empty()).then(|| text.to_string());
    }
    let authority = &text[..text.find(['/', '?', '#']).unwrap_or(text.len())];
    let host = match authority.split_once(':') {
        Some((host, port)) => {
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            host
        }
        None => authority,
    };
    is_host(host).then(|| format!("https://{text}"))
}

/// Dot-separated labels of letters, digits, and hyphens, ending in a
/// top-level domain of two or more letters that is not a file extension.
fn is_host(host: &str) -> bool {
    let Some((names, tld)) = host.rsplit_once('.') else {
        return false;
    };
    tld.chars().count() >= 2
        && tld.chars().all(char::is_alphabetic)
        && !FILE_EXTENSIONS.contains(&tld.to_lowercase().as_str())
        && names.split('.').all(is_label)
}

fn is_label(label: &str) -> bool {
    !label.is_empty()
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label.chars().all(|c| c.is_alphanumeric() || c == '-')
}

/// The host of a URL template, for the subtitle.
fn host_of(template: &str) -> &str {
    let rest = template
        .split_once("://")
        .map_or(template, |(_, rest)| rest);
    rest.find(['/', '?', '#']).map_or(rest, |end| &rest[..end])
}

/// The candidate that opens `url`, an address the user typed.
fn open_address(url: String, matched: Match) -> Candidate {
    let item = ResultItem {
        id: "web:open".into(),
        title: format!("Open {url}"),
        subtitle: "Web address".into(),
        kind: Kind::Web,
        icon: None,
    };
    Candidate::new(item, Action::Open { target: url }, matched)
}

/// A web search fallback for every query, and the address itself when the
/// query is one.
pub struct WebProvider {
    name: String,
    template: String,
    host: String,
}

impl WebProvider {
    /// `name` and `template` are the settings `webSearchName` and
    /// `webSearchUrl`.
    pub fn new(name: &str, template: &str) -> Self {
        WebProvider {
            name: name.into(),
            template: template.into(),
            host: host_of(template).into(),
        }
    }
}

impl Provider for WebProvider {
    fn id(&self) -> &'static str {
        "web"
    }

    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        if query.is_empty() {
            return;
        }
        // The text as typed: folding would change what the engine searches.
        let text = query.text();
        if let Some(url) = as_url(text) {
            let matched = Match {
                tier: Tier::Exact,
                score: 1_000_000_000,
            };
            out.push(open_address(url, matched));
        }
        let item = ResultItem {
            id: "web:search".into(),
            title: format!("Search {} for \"{text}\"", self.name),
            subtitle: self.host.clone(),
            kind: Kind::Web,
            icon: None,
        };
        let action = Action::Open {
            target: search_url(&self.template, text),
        };
        let matched = Match {
            tier: Tier::Fuzzy,
            score: 0,
        };
        out.push(Candidate {
            fallback: true,
            remember: false,
            ..Candidate::new(item, action, matched)
        });
    }

    /// A typed address lives only in its query, so it is rebuilt from the
    /// query that picked it; the search fallback is never remembered.
    fn lookup(&self, id: &str, query: &str) -> Option<Candidate> {
        if id != "web:open" {
            return None;
        }
        Some(open_address(as_url(query)?, BY_ID))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Outcome};
    use crate::provider::tests::item;
    use crate::settings::Settings;

    const GOOGLE: &str = "https://www.google.com/search?q={query}";

    fn search(provider: &WebProvider, text: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        provider.search(&Query::new(text), &mut out);
        out
    }

    fn google() -> WebProvider {
        WebProvider::new("Google", GOOGLE)
    }

    #[test]
    fn search_url_percent_encodes_the_query_as_utf8_with_spaces_as_20() {
        assert_eq!(
            search_url(GOOGLE, "ce mai faci & 100%"),
            "https://www.google.com/search?q=ce%20mai%20faci%20%26%20100%25"
        );
        assert_eq!(
            search_url(GOOGLE, "ș"),
            "https://www.google.com/search?q=%C8%99"
        );
    }

    #[test]
    fn search_url_keeps_unreserved_characters_and_fills_every_placeholder() {
        assert_eq!(
            search_url("https://x.ro/{query}?q={query}", "a-b_c.d~E9"),
            "https://x.ro/a-b_c.d~E9?q=a-b_c.d~E9"
        );
        assert_eq!(search_url("https://x.ro/", "abc"), "https://x.ro/");
    }

    #[test]
    fn as_url_prefixes_a_bare_host_with_https() {
        assert_eq!(as_url("github.com").as_deref(), Some("https://github.com"));
        for host in ["claude.ai", "docs.rs", "bun.sh"] {
            assert_eq!(as_url(host), Some(format!("https://{host}")), "{host}");
        }
        assert_eq!(as_url("x.ro/a?b=1").as_deref(), Some("https://x.ro/a?b=1"));
        assert_eq!(
            as_url("crates.io/serde?x=1#top").as_deref(),
            Some("https://crates.io/serde?x=1#top")
        );
        assert_eq!(
            as_url("example.com:8080/a").as_deref(),
            Some("https://example.com:8080/a")
        );
        assert_eq!(
            as_url("my-site.co.uk").as_deref(),
            Some("https://my-site.co.uk")
        );
        assert_eq!(as_url("GitHub.COM").as_deref(), Some("https://GitHub.COM"));
        assert_eq!(as_url("școala.ro").as_deref(), Some("https://școala.ro"));
    }

    #[test]
    fn as_url_returns_an_http_or_https_address_as_typed() {
        assert_eq!(
            as_url("https://x.ro/a?b=1").as_deref(),
            Some("https://x.ro/a?b=1")
        );
        assert_eq!(
            as_url("http://localhost:3000").as_deref(),
            Some("http://localhost:3000")
        );
        assert_eq!(as_url("HTTP://X.ro").as_deref(), Some("HTTP://X.ro"));
        assert_eq!(as_url("https://"), None);
        assert_eq!(as_url("https://a b.ro"), None);
    }

    #[test]
    fn as_url_rejects_what_is_not_an_address() {
        for text in [
            "",
            "localhost:3000",
            "hello world.com",
            "v1.2",
            "1.2.3.4",
            "file.txt",
            "report.PDF",
            "a.b",
            ".com",
            "a..com",
            "-a.com",
            "a-.com",
            "a_b.com",
            "me@example.com",
            "example.com:",
            "example.com:80a",
            "example.c0m",
            "ftp://example.com",
            "notes.html",
            "main.go",
            "app.py",
            "config.yml",
            "Node.JS",
        ] {
            assert_eq!(as_url(text), None, "{text}");
        }
    }

    #[test]
    fn as_url_rejects_every_listed_file_extension() {
        for ext in [
            "txt", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "png", "jpg", "jpeg", "gif",
            "zip", "exe", "md", "json", "csv",
        ] {
            assert_eq!(as_url(&format!("name.{ext}")), None, "{ext}");
        }
    }

    #[test]
    fn the_fallback_carries_the_query_exactly_as_typed() {
        let found = search(&google(), "  Ce mai  Faci & 100%  ");
        assert_eq!(found.len(), 1);
        let fallback = &found[0];
        assert_eq!(fallback.item.id, "web:search");
        assert_eq!(
            fallback.item.title,
            "Search Google for \"Ce mai  Faci & 100%\""
        );
        assert_eq!(fallback.item.subtitle, "www.google.com");
        assert_eq!(fallback.item.kind, Kind::Web);
        assert_eq!(
            fallback.action,
            Action::Open {
                target: "https://www.google.com/search?q=Ce%20mai%20%20Faci%20%26%20100%25".into()
            }
        );
        assert!(fallback.fallback);
        assert!(!fallback.remember);
        assert!(!fallback.pinned);
        assert_eq!(fallback.confirm, None);
    }

    #[test]
    fn the_fallback_follows_the_engine_name_and_host_from_the_settings() {
        let provider = WebProvider::new("DuckDuckGo", "https://duckduckgo.com/?q={query}");
        let found = search(&provider, "rust");
        assert_eq!(found[0].item.title, "Search DuckDuckGo for \"rust\"");
        assert_eq!(found[0].item.subtitle, "duckduckgo.com");
        for (template, host) in [
            ("localhost:8080/s?q={query}", "localhost:8080"),
            ("https://example.com?q={query}", "example.com"),
            ("https://example.com", "example.com"),
        ] {
            let provider = WebProvider::new("Local", template);
            assert_eq!(search(&provider, "x")[0].item.subtitle, host, "{template}");
        }
    }

    #[test]
    fn an_empty_query_has_no_fallback() {
        assert!(search(&google(), "").is_empty());
        assert!(search(&google(), "   ").is_empty());
    }

    #[test]
    fn an_address_also_gets_a_normal_exact_candidate_to_open_it() {
        let found = search(&google(), "github.com");
        assert_eq!(found.len(), 2);
        let open = &found[0];
        assert_eq!(open.item.id, "web:open");
        assert_eq!(open.item.title, "Open https://github.com");
        assert_eq!(open.item.kind, Kind::Web);
        assert_eq!(
            open.action,
            Action::Open {
                target: "https://github.com".into()
            }
        );
        assert_eq!(open.matched.tier, Tier::Exact);
        assert!(!open.fallback);
        assert_eq!(found[1].item.id, "web:search");
        assert!(search(&google(), "github")[..]
            .iter()
            .all(|c| c.item.id != "web:open"));
    }

    #[test]
    fn finds_a_typed_address_by_its_id_and_query_as_a_search_does() {
        let found = search(&google(), "github.com").remove(0);
        let expected = Candidate {
            matched: BY_ID,
            ..found
        };
        assert_eq!(google().lookup("web:open", "github.com"), Some(expected));
        assert_eq!(google().lookup("web:open", "ce mai faci"), None);
        assert_eq!(google().lookup("web:search", "github.com"), None);
    }

    #[test]
    fn the_fallback_is_the_last_result_and_an_address_comes_before_it() {
        struct Apps;
        impl Provider for Apps {
            fn id(&self) -> &'static str {
                "apps"
            }
            fn search(&self, _query: &Query, out: &mut Vec<Candidate>) {
                let matched = Match {
                    tier: Tier::Fuzzy,
                    score: 1,
                };
                let action = Action::Open {
                    target: "app".into(),
                };
                out.push(Candidate::new(item("app:x", "X"), action, matched));
            }
        }
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Apps));
        engine.add_provider(Box::new(google()));
        let ids =
            |text: &str| -> Vec<String> { engine.search(text).into_iter().map(|r| r.id).collect() };
        assert_eq!(ids("xyz"), ["app:x", "web:search"]);
        assert_eq!(ids("x.com"), ["web:open", "app:x", "web:search"]);
        assert!(ids("").is_empty());
        // Running the fallback is not remembered, and runs at once.
        engine.search("xyz");
        assert!(matches!(
            engine.execute("web:search", false, 10),
            Outcome::Run { hide: true, .. }
        ));
        assert!(engine.search("").is_empty());
    }
}
