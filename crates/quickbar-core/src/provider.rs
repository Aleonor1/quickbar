//! The contract every source of results implements.

use std::sync::Arc;

use crate::item::{Action, ResultItem};
use crate::matcher::{Match, Query, Tier};

/// A source of results. `search` runs on every keystroke, in memory only.
pub trait Provider: Send + Sync {
    /// Stable provider id, e.g. `"apps"`; it sets the tie-break priority.
    fn id(&self) -> &'static str;
    /// Appends a candidate for every item that matches `query`.
    fn search(&self, query: &Query, out: &mut Vec<Candidate>);
    /// The candidate `search` would give for `id`, matched as [`BY_ID`],
    /// found without matching anything; `None` when this provider does not
    /// have it. `query` is the folded query that picked `id` most, for a
    /// candidate built from the query (a typed address). Every provider whose
    /// candidates are remembered implements it, so the empty query lists the
    /// recent items without searching.
    fn lookup(&self, _id: &str, _query: &str) -> Option<Candidate> {
        None
    }
    /// Appends the candidates this provider lists on the empty bar, before
    /// the recent items; none by default.
    fn empty(&self, _out: &mut Vec<Candidate>) {}
}

/// The match of a candidate found by its id: there is no query to score.
pub const BY_ID: Match = Match {
    tier: Tier::Exact,
    score: 0,
};

/// A shared provider is a provider too, so a background indexer can keep a
/// handle on the provider the engine owns.
impl<P: Provider + ?Sized> Provider for Arc<P> {
    fn id(&self) -> &'static str {
        (**self).id()
    }

    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        (**self).search(query, out)
    }

    fn lookup(&self, id: &str, query: &str) -> Option<Candidate> {
        (**self).lookup(id, query)
    }

    fn empty(&self, out: &mut Vec<Candidate>) {
        (**self).empty(out)
    }
}

/// One match from a provider, with everything the engine needs to rank and
/// run it.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub item: ResultItem,
    pub action: Action,
    /// Run instead of `action` on Shift+Enter or Ctrl+Enter.
    pub alt_action: Option<Action>,
    pub matched: Match,
    /// The provider's own order, higher first, 0 by default: compared after
    /// provider priority and before the title, so it only breaks ties inside
    /// one provider and `matched` stays comparable across providers.
    pub order: u32,
    /// Ranked below every other result (web search).
    pub fallback: bool,
    /// Ranked above every other result (calculator answer).
    pub pinned: bool,
    /// Asked before running: the first execute returns this message.
    pub confirm: Option<String>,
    /// `false` keeps the candidate out of frecency.
    pub remember: bool,
    /// Ranked first within its match tier, after learned picks (an open
    /// window above the app that would start a new copy).
    pub boost: bool,
}

impl Candidate {
    /// A plain candidate: no alternate action, no own order, not pinned, not
    /// a fallback, no confirmation, remembered, not boosted.
    pub fn new(item: ResultItem, action: Action, matched: Match) -> Self {
        Candidate {
            item,
            action,
            alt_action: None,
            matched,
            order: 0,
            fallback: false,
            pinned: false,
            confirm: None,
            remember: true,
            boost: false,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::clipboard::ClipboardProvider;
    use crate::commands::CommandsProvider;
    use crate::item::Kind;
    use crate::matcher::{score, Target};
    use crate::web::WebProvider;

    pub(crate) fn item(id: &str, title: &str) -> ResultItem {
        ResultItem {
            id: id.into(),
            title: title.into(),
            subtitle: String::new(),
            kind: Kind::App,
            icon: None,
        }
    }

    struct One;

    impl Provider for One {
        fn id(&self) -> &'static str {
            "one"
        }

        fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
            if let Some(matched) = score(query, &Target::new("Notepad")) {
                let action = Action::Open {
                    target: "notepad".into(),
                };
                out.push(Candidate::new(
                    item("one:notepad", "Notepad"),
                    action,
                    matched,
                ));
            }
        }
    }

    #[test]
    fn a_new_candidate_is_plain() {
        let matched = score(&Query::new("note"), &Target::new("Notepad")).unwrap();
        let action = Action::Open {
            target: "notepad".into(),
        };
        let candidate = Candidate::new(item("one:notepad", "Notepad"), action.clone(), matched);
        assert_eq!(candidate.item.id, "one:notepad");
        assert_eq!(candidate.action, action);
        assert_eq!(candidate.matched, matched);
        assert_eq!(candidate.alt_action, None);
        assert!(!candidate.fallback);
        assert!(!candidate.pinned);
        assert_eq!(candidate.confirm, None);
        assert!(candidate.remember);
        assert!(!candidate.boost);
    }

    #[test]
    fn a_shared_provider_searches_like_the_provider_it_shares() {
        let shared: Arc<dyn Provider> = Arc::new(One);
        let boxed: Box<dyn Provider> = Box::new(Arc::clone(&shared));
        assert_eq!(boxed.id(), "one");
        let mut out = Vec::new();
        boxed.search(&Query::new("note"), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].item.title, "Notepad");
    }

    #[test]
    fn a_provider_finds_no_id_unless_it_looks_ids_up() {
        assert_eq!(One.lookup("one:notepad", "note"), None);
    }

    #[test]
    fn a_provider_lists_nothing_on_the_empty_bar_by_default() {
        let mut out = Vec::new();
        One.empty(&mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn a_shared_provider_lists_on_the_empty_bar_like_the_provider_it_shares() {
        let clipboard = Arc::new(ClipboardProvider::new(10, Box::new(|| 1)).on_empty_bar(10));
        clipboard.push("alpha");
        let shared: Arc<dyn Provider> = clipboard.clone();
        let boxed: Box<dyn Provider> = Box::new(shared);
        let (mut found, mut expected) = (Vec::new(), Vec::new());
        boxed.empty(&mut found);
        Provider::empty(&*clipboard, &mut expected);
        assert_eq!(found, expected);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn a_shared_provider_looks_up_like_the_provider_it_shares() {
        let shared: Box<dyn Provider> = Box::new(Arc::new(CommandsProvider::new()));
        let quit = shared.lookup("cmd:quit", "quit");
        assert_eq!(quit, CommandsProvider::new().lookup("cmd:quit", "quit"));
        assert_eq!(quit.unwrap().item.title, "Quit quickbar");
        assert_eq!(shared.lookup("cmd:nope", "nope"), None);
        // The query reaches the shared provider too.
        let web = Arc::new(WebProvider::new("Web", "https://example.com/?q={query}"));
        let web: Box<dyn Provider> = Box::new(web);
        let address = web.lookup("web:open", "github.com").unwrap();
        assert_eq!(address.item.title, "Open https://github.com");
    }
}
