//! Transparent keyword/metadata classification of news items.
//!
//! This is Steelwire's own labelling and is shown as such in the UI; it is never a statement by the
//! publisher. Rules are plain regular expressions so they are easy to review and extend. Several
//! detailed rules feed each of the six topics people see; the exploitation rule also sets the
//! "exploitation reported" flag, which means a keyword matched, not that exploitation is confirmed.

use regex::Regex;
use std::sync::LazyLock;

pub const VULNS: &str = "Vulnerabilities";
pub const THREATS: &str = "Threat Intelligence";
pub const MALWARE: &str = "Malware";
pub const BREACHES: &str = "Data Breaches";
pub const RESEARCH: &str = "Security Research";
pub const ADVISORIES: &str = "Industry & Advisories";

/// The six topics, in the order the interface lists them. An article's first topic in this order is its main one.
pub const ALL: &[&str] = &[VULNS, THREATS, MALWARE, BREACHES, RESEARCH, ADVISORIES];

/// A rule: any `strong` hit anywhere is enough; `weak` keywords need to appear in the title, or at least twice
/// (distinct terms) in the description, to avoid incidental matches. `exploitation` marks the rule behind the flag.
struct Rule {
    category: &'static str,
    exploitation: bool,
    strong: Regex,
    weak: Regex,
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let mk = |category: &'static str, exploitation: bool, strong: &str, weak: &str| Rule {
        category,
        exploitation,
        strong: Regex::new(&format!("(?i)(?:{strong})")).expect("valid strong regex"),
        weak: Regex::new(&format!("(?i)(?:{weak})")).expect("valid weak regex"),
    };
    let rule = |category: &'static str, strong: &str, weak: &str| mk(category, false, strong, weak);
    vec![
        rule(
            VULNS,
            r"\bcve-\d{4}-\d{4,}\b|\bzero-?day\b|\b0-day\b|\bremote code execution\b|\bcvss\b",
            r"\bvulnerabilit\w*|\bsecurity (update|patch|flaw|bug)s?\b|\bpatch(es|ed)?\b|\brce\b|\bprivilege escalation\b|\bbuffer overflow\b",
        ),
        mk(
            VULNS,
            true,
            r"\bactively exploited\b|\bexploited in the wild\b|\bunder (active )?(attack|exploitation)\b|\bmass exploitation\b|\bknown exploited\b|\bweaponi[sz]\w*\b",
            r"\bexploitation\b|\bproof-of-concept\b|\bpoc exploit\b|\bexploit(s|ed)?\b",
        ),
        rule(
            MALWARE,
            r"\bransomware\b|\bmalware\b|\binfostealer\b|\bbotnet\b|\bwiper\b|\bspyware\b|\brootkit\b|\btrojan\b|\blockbit\b",
            r"\bstealer\b|\bbackdoor\w*\b|\bloader\b|\bextortion\b|\bphishing\b",
        ),
        rule(
            BREACHES,
            r"\bdata breach\b|\bdata leak\w*\b|\bexposed (database|data|records)\b|\bexfiltrat\w+",
            r"\bbreach(ed|es)?\b|\bleaked\b|\bstolen data\b|\bcompromised (accounts|credentials)\b",
        ),
        rule(
            THREATS,
            r"\bapt\s?\d+\b|\bthreat actors?\b|\bstate-sponsored\b|\bnation-state\b|\blazarus\b|\bhacktivis\w+|\bfin\d{1,2}\b|\bunc\d{4}\b|\bscattered spider\b|\b(salt|volt|flax) typhoon\b",
            r"\bapt\b|\bcybercrime (group|gang)s?\b|\bta\d{3}\b",
        ),
        rule(
            RESEARCH,
            r"\bsql injection\b|\bxss\b|\bcsrf\b|\bssrf\b|\bcross-site\b|\bdeserialization\b|\bcode injection\b|\bsupply[- ]chain\b",
            r"\bappsec\b|\bnpm\b|\bpypi\b|\bopen[- ]source (package|library|project)s?\b|\bweb application\b|\bapi security\b",
        ),
        rule(
            RESEARCH,
            r"\bprompt injection\b|\bllms?\b|\bchatgpt\b|\bgenerative ai\b|\bai agents?\b|\bmodel context protocol\b|\bartificial intelligence\b|\bdeepfakes?\b",
            r"\bai\b|\bcopilot\b|\bmachine learning\b|\bmcp\b",
        ),
        rule(
            ADVISORIES,
            r"\bgdpr\b|\bsurveillance\b|\blegislat\w+|\bftc\b|\bcongress\b|\bsenate\b",
            r"\bprivacy\b|\bregulat\w+|\bfined\b|\bcompliance\b|\bpolicy\b|\blawsuit\b",
        ),
        rule(
            RESEARCH,
            r"\btechnical analysis\b|\bdeep dive\b|\breverse engineer\w*\b|\bwhitepaper\b",
            r"\bwe (analy[sz]ed|investigated|found)\b|\bresearchers? (found|discovered|uncovered)\b",
        ),
    ]
});

fn distinct_hits(re: &Regex, text: &str) -> usize {
    let mut seen: Vec<String> = Vec::new();
    for m in re.find_iter(text) {
        let s = m.as_str().to_ascii_lowercase();
        if !seen.contains(&s) {
            seen.push(s);
        }
    }
    seen.len()
}

static CVE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bCVE-\d{4}-\d{4,7}\b").expect("valid cve regex"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    pub categories: Vec<&'static str>,
    /// "exploitation" (a keyword about exploitation matched; not confirmation) or "official" (a government source);
    /// Steelwire's own flag, never a publisher urgency label.
    pub highlight: Option<&'static str>,
    pub cves: Vec<String>,
}

pub fn classify(title: &str, description: &str, source_kind: &str) -> Classification {
    let text = format!("{title}\n{description}");
    let hits: Vec<&Rule> = RULES.iter().filter(|r| r.strong.is_match(&text) || r.weak.is_match(title) || distinct_hits(&r.weak, description) >= 2).collect();
    let exploitation = hits.iter().any(|r| r.exploitation);
    let mut categories: Vec<&'static str> = ALL.iter().copied().filter(|c| hits.iter().any(|r| r.category == *c)).collect();
    for (kind, cat) in [("official", ADVISORIES), ("research", RESEARCH)] {
        if source_kind == kind && !categories.contains(&cat) {
            categories.push(cat);
        }
    }
    categories.sort_by_key(|c| ALL.iter().position(|x| x == c));
    let highlight = if exploitation {
        Some("exploitation")
    } else if source_kind == "official" {
        Some("official")
    } else {
        None
    };
    Classification { categories, highlight, cves: extract_cves(&text) }
}

pub fn extract_cves(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in CVE_RE.find_iter(text) {
        let c = m.as_str().to_ascii_uppercase();
        if !out.contains(&c) {
            out.push(c);
        }
        if out.len() >= 20 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_keywords() {
        let c = classify("Critical RCE in Fortinet VPN actively exploited", "CVE-2025-1234 patch released", "publication");
        assert_eq!(c.categories, vec![VULNS], "vulnerability and exploitation rules both feed one topic");
        assert_eq!(c.highlight, Some("exploitation"));
        assert_eq!(c.cves, vec!["CVE-2025-1234"]);
        let c = classify("LockBit affiliate leaks stolen data after breach", "", "publication");
        assert_eq!(c.categories, vec![MALWARE, BREACHES], "listed in the fixed topic order");
        assert_eq!(c.highlight, None, "no exploitation keyword, no flag");
    }

    #[test]
    fn official_and_research_sources_add_their_category() {
        let c = classify("Weekly bulletin", "", "official");
        assert_eq!(c.categories, vec![ADVISORIES]);
        assert_eq!(c.highlight, Some("official"));
        let c = classify("A look at tooling", "", "research");
        assert!(c.categories.contains(&RESEARCH));
        assert_eq!(c.highlight, None);
    }

    #[test]
    fn avoids_substring_false_positives() {
        // "ai" inside words and "rce" inside "source" must not match.
        let c = classify("Maintaining a sustainable open source community", "", "publication");
        assert!(!c.categories.contains(&RESEARCH));
        assert!(!c.categories.contains(&VULNS));
        assert!(classify("New AI agent attack", "", "publication").categories.contains(&RESEARCH));
    }

    #[test]
    fn one_weak_mention_in_the_description_is_not_enough() {
        let c = classify("Friday Squid Blogging", "A note on policy and squid populations.", "publication");
        assert!(c.categories.is_empty(), "{:?}", c.categories);
        // Two distinct weak terms in the description do qualify.
        let c = classify("Quarterly review", "New privacy rules and a lawsuit over tracking.", "publication");
        assert_eq!(c.categories, vec![ADVISORIES]);
    }

    #[test]
    fn vendor_names_alone_no_longer_make_a_topic() {
        assert!(classify("Cisco reports quarterly earnings", "", "publication").categories.is_empty());
        assert_eq!(classify("APT29 targets diplomats", "", "publication").categories, vec![THREATS]);
    }

    #[test]
    fn extracts_and_dedupes_cves() {
        assert_eq!(extract_cves("cve-2024-3094, CVE-2024-3094 and CVE-2021-44228."), vec!["CVE-2024-3094", "CVE-2021-44228"]);
        assert!(extract_cves("CVE-24-1").is_empty());
    }
}
