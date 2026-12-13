//! Matching a typed query against a target title, in match tiers.

use crate::text::fold;

/// Folds `text` and collapses its whitespace to single spaces.
fn normalize(text: &str) -> String {
    fold(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A typed query, folded once per keystroke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    text: String,
    folded: String,
    words: Vec<Vec<char>>,
    /// The folded characters without spaces, for initials and fuzzy matching.
    compact: Vec<char>,
}

impl Query {
    pub fn new(text: &str) -> Self {
        let folded = normalize(text);
        Query {
            text: text.trim().to_string(),
            words: folded.split(' ').map(|w| w.chars().collect()).collect(),
            compact: folded.chars().filter(|c| *c != ' ').collect(),
            folded,
        }
    }

    /// The folded query with single spaces between words: the key frecency
    /// learns picks under.
    pub fn folded(&self) -> &str {
        &self.folded
    }

    pub fn is_empty(&self) -> bool {
        self.folded.is_empty()
    }

    /// What the user typed, trimmed but not folded: for URLs and titles.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// A searchable title, folded and split into words once, when it is indexed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    folded: String,
    chars: Vec<char>,
    /// Indexes into `chars` where a word starts: a letter or digit at the
    /// start or after any other character.
    word_starts: Vec<usize>,
}

impl Target {
    pub fn new(text: &str) -> Self {
        let folded = normalize(text);
        let chars: Vec<char> = folded.chars().collect();
        let word_starts = (0..chars.len())
            .filter(|&i| chars[i].is_alphanumeric() && (i == 0 || !chars[i - 1].is_alphanumeric()))
            .collect();
        Target {
            folded,
            chars,
            word_starts,
        }
    }

    pub fn folded(&self) -> &str {
        &self.folded
    }
}

/// How a query matched, from weakest to strongest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    Fuzzy,
    Substring,
    Initials,
    WordPrefix,
    Prefix,
    Exact,
}

/// A match: its tier, and inside the tier a score where higher is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub tier: Tier,
    pub score: u32,
}

/// Scores `query` against `target`; `None` when it does not match at all.
pub fn score(query: &Query, target: &Target) -> Option<Match> {
    if query.is_empty() {
        return None;
    }
    let (tier, start, gaps) = if target.folded == query.folded {
        (Tier::Exact, 0, 0)
    } else if target.folded.starts_with(&query.folded) {
        (Tier::Prefix, 0, 0)
    } else if let Some((start, gaps)) = word_prefix(query, target) {
        (Tier::WordPrefix, start, gaps)
    } else if let Some((start, gaps)) = initials(query, target) {
        (Tier::Initials, start, gaps)
    } else if let Some(byte) = target.folded.find(&query.folded) {
        (Tier::Substring, target.folded[..byte].chars().count(), 0)
    } else {
        let (start, gaps) = fuzzy(query, target)?;
        (Tier::Fuzzy, start, gaps)
    };
    // Fewer skipped characters first, then an earlier start, then a shorter
    // target; each part is capped so it cannot spill into the next.
    let cap = |n: usize| n.min(999) as u32;
    let score =
        1_000_000_000 - cap(gaps) * 1_000_000 - cap(start) * 1_000 - cap(target.chars.len());
    Some(Match { tier, score })
}

/// Every query word starts a target word, in order: (start, skipped chars).
fn word_prefix(query: &Query, target: &Target) -> Option<(usize, usize)> {
    let mut words = target.word_starts.iter();
    let (mut start, mut end, mut matched) = (None, 0, 0);
    for word in &query.words {
        // A word with punctuation ("e-mail") spans word starts: the next
        // query word starts after it.
        let &at = words.find(|&&at| at >= end && target.chars[at..].starts_with(word))?;
        start.get_or_insert(at);
        end = at + word.len();
        matched += word.len();
    }
    let start = start?;
    Some((start, end - start - matched))
}

/// The query letters are initials of target words, in order.
fn initials(query: &Query, target: &Target) -> Option<(usize, usize)> {
    let mut words = target.word_starts.iter();
    let (mut start, mut end) = (None, 0);
    for c in &query.compact {
        let &at = words.find(|&&at| target.chars[at] == *c)?;
        start.get_or_insert(at);
        end = at + 1;
    }
    let start = start?;
    Some((start, end - start - query.compact.len()))
}

/// The query letters appear in order: the tightest such span.
fn fuzzy(query: &Query, target: &Target) -> Option<(usize, usize)> {
    let (first, rest) = query.compact.split_first()?;
    let mut best: Option<(usize, usize)> = None;
    for start in (0..target.chars.len()).filter(|&i| target.chars[i] == *first) {
        let mut end = start;
        for c in rest {
            // From this start the earliest next letter gives the shortest span.
            match target.chars[end + 1..].iter().position(|t| t == c) {
                Some(offset) => end += 1 + offset,
                None => return best.map(|(gaps, start)| (start, gaps)),
            }
        }
        let gaps = end + 1 - start - query.compact.len();
        if best.is_none_or(|(least, _)| gaps < least) {
            best = Some((gaps, start));
        }
    }
    best.map(|(gaps, start)| (start, gaps))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tier(query: &str, target: &str) -> Option<Tier> {
        score(&Query::new(query), &Target::new(target)).map(|m| m.tier)
    }

    fn points(query: &str, target: &str) -> u32 {
        score(&Query::new(query), &Target::new(target))
            .expect("should match")
            .score
    }

    #[test]
    fn tiers_for_visual_studio_code() {
        let target = "Visual Studio Code";
        assert_eq!(tier("visual studio code", target), Some(Tier::Exact));
        assert_eq!(tier("vis", target), Some(Tier::Prefix));
        assert_eq!(tier("stu", target), Some(Tier::WordPrefix));
        assert_eq!(tier("vsc", target), Some(Tier::Initials));
        assert_eq!(tier("dio", target), Some(Tier::Substring));
        assert_eq!(tier("vsco", target), Some(Tier::Fuzzy));
        assert_eq!(tier("xyz", target), None);
    }

    #[test]
    fn tiers_are_ordered_weakest_first() {
        assert!(Tier::Fuzzy < Tier::Substring);
        assert!(Tier::Substring < Tier::Initials);
        assert!(Tier::Initials < Tier::WordPrefix);
        assert!(Tier::WordPrefix < Tier::Prefix);
        assert!(Tier::Prefix < Tier::Exact);
    }

    #[test]
    fn matching_ignores_diacritics_in_both_directions() {
        assert_eq!(tier("scoala", "Școala"), Some(Tier::Exact));
        assert_eq!(tier("școala", "Scoala"), Some(Tier::Exact));
        assert_eq!(
            tier("raport scoala", "Raport Școală.docx"),
            Some(Tier::Prefix)
        );
    }

    #[test]
    fn words_start_after_spaces_and_punctuation_and_match_in_order() {
        assert_eq!(tier("docx", "Raport Școală.docx"), Some(Tier::WordPrefix));
        assert_eq!(
            tier("vis cod", "Visual Studio Code"),
            Some(Tier::WordPrefix)
        );
        assert_eq!(tier("code vis", "Visual Studio Code"), None);
    }

    #[test]
    fn query_whitespace_is_normalized() {
        let query = Query::new("  Visual   STUDIO ");
        assert_eq!(query.folded(), "visual studio");
        assert_eq!(
            tier("  visual   studio code ", "Visual Studio Code"),
            Some(Tier::Exact)
        );
        assert_eq!(Target::new("Ab  Cd").folded(), "ab cd");
    }

    #[test]
    fn keeps_the_typed_text_trimmed() {
        let query = Query::new("  Ce mai  faci & Școală ");
        assert_eq!(query.text(), "Ce mai  faci & Școală");
        assert_eq!(query.folded(), "ce mai faci & scoala");
    }

    #[test]
    fn the_stronger_tier_wins_when_a_query_reaches_two() {
        // "ab" is a substring of "xab" and the initials of "Aa Bb".
        assert_eq!(tier("ab", "Xab Aa Bb"), Some(Tier::Initials));
    }

    #[test]
    fn a_query_word_with_punctuation_never_overlaps_the_next() {
        assert_eq!(
            tier("e-mail mail", "Send e-mail mail"),
            Some(Tier::WordPrefix)
        );
        assert!(
            points("e-mail mail", "Send e-mail mail") > points("e-mail mail", "Send e-mail x mail")
        );
    }

    #[test]
    fn an_empty_query_matches_nothing() {
        assert!(Query::new("   ").is_empty());
        assert_eq!(tier("", "Visual Studio Code"), None);
        assert_eq!(tier("x", ""), None);
    }

    #[test]
    fn an_earlier_match_scores_higher_within_a_tier() {
        assert_eq!(tier("ode", "code xyz"), Some(Tier::Substring));
        assert_eq!(tier("ode", "xyz code"), Some(Tier::Substring));
        assert!(points("ode", "code xyz") > points("ode", "xyz code"));
    }

    #[test]
    fn a_more_contiguous_match_scores_higher_within_a_tier() {
        assert_eq!(tier("acd", "abcdx"), Some(Tier::Fuzzy));
        assert_eq!(tier("acd", "abbcd"), Some(Tier::Fuzzy));
        assert!(points("acd", "abcdx") > points("acd", "abbcd"));
        // The tightest alignment counts, not the first one found.
        assert!(points("ace", "axxce abce") > points("ace", "axxce"));
        assert!(points("vsc", "Visual Studio Code") > points("vc", "Visual Studio Code"));
    }

    #[test]
    fn a_shorter_target_scores_higher_for_the_same_match() {
        assert_eq!(tier("vis", "Visual Studio"), Some(Tier::Prefix));
        assert!(points("vis", "Visual") > points("vis", "Visual Studio"));
        assert!(points("stu", "Visual Studio") > points("stu", "Visual Studio Code"));
    }
}
