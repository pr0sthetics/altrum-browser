//! Local content-blocking rules for WebKitGTK's content filter.
//!
//! Altrum bundles its own locally authored rule sets (no third-party list is
//! copied or downloaded). The host lists name well-known analytics, ad,
//! telemetry and social-widget endpoints; they are a curated starter set, not
//! a comprehensive filter list, and they do not try to cover every tracker.
//! Rules are compiled into the JSON format WebKitGTK's content filter store
//! accepts and applied to site views with WebKit's native blocker. Nothing is
//! fetched or updated at runtime: the rules ship with each Altrum release,
//! there is no remote list subscription, and this module is transparent about
//! what they contain. WebKitGTK does not report how many requests it blocked,
//! so Altrum never shows a count.

use serde::Serialize;

use crate::config::BlockingConfig;

pub const MAX_EXCEPTIONS: usize = 256;
/// Preset identifiers accepted in config and patches.
pub const PRESETS: [&str; 3] = ["standard", "strict", "custom"];

/// One rule category: a named set of host patterns.
#[derive(Clone, Copy, Debug)]
pub struct RuleCategory {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// Included in the Standard preset.
    pub standard: bool,
    /// Included in the Strict preset.
    pub strict: bool,
    /// Hosts blocked entirely (the host and its subdomains).
    pub hosts: &'static [&'static str],
    /// host + path-prefix rules for hosts that also serve first-party content.
    pub paths: &'static [(&'static str, &'static str)],
}

pub const CATEGORIES: &[RuleCategory] = &[
    RuleCategory {
        id: "trackers",
        label: "Analytics and trackers",
        description: "Analytics beacons, session replay and cross-site measurement scripts.",
        standard: true,
        strict: true,
        hosts: &[
            "google-analytics.com",
            "googletagmanager.com",
            "scorecardresearch.com",
            "hotjar.com",
            "hotjar.io",
            "mixpanel.com",
            "segment.io",
            "segment.com",
            "amplitude.com",
            "matomo.cloud",
            "quantserve.com",
            "quantcount.com",
            "chartbeat.com",
            "chartbeat.net",
            "fullstory.com",
            "clarity.ms",
            "mouseflow.com",
            "crazyegg.com",
            "inspectlet.com",
            "luckyorange.com",
            "smartlook.com",
            "logrocket.com",
            "lr-ingest.io",
            "heapanalytics.com",
            "heap.io",
            "kissmetrics.com",
            "statcounter.com",
            "histats.com",
            "omtrdc.net",
            "2o7.net",
            "demdex.net",
            "everesttech.net",
            "adobedtm.com",
            "sc-static.net",
            "snap.licdn.com",
            "posthog.com",
            "optimizely.com",
            "clicktale.net",
        ],
        paths: &[],
    },
    RuleCategory {
        id: "ads",
        label: "Advertising",
        description: "Ad exchanges, ad servers and sponsored-content networks.",
        standard: true,
        strict: true,
        hosts: &[
            "doubleclick.net",
            "googlesyndication.com",
            "googleadservices.com",
            "googletagservices.com",
            "2mdn.net",
            "adnxs.com",
            "rubiconproject.com",
            "pubmatic.com",
            "openx.net",
            "criteo.com",
            "criteo.net",
            "taboola.com",
            "outbrain.com",
            "amazon-adsystem.com",
            "adform.net",
            "casalemedia.com",
            "contextweb.com",
            "indexww.com",
            "adsrvr.org",
            "thetradedesk.com",
            "smartadserver.com",
            "adroll.com",
            "moatads.com",
            "serving-sys.com",
            "revcontent.com",
            "mgid.com",
            "zemanta.com",
            "sharethrough.com",
            "teads.tv",
            "spotxchange.com",
            "spotx.tv",
            "yieldmo.com",
            "bidswitch.net",
            "33across.com",
            "gumgum.com",
            "adsafeprotected.com",
            "doubleverify.com",
            "flashtalking.com",
            "sizmek.com",
            "yieldlab.net",
            "stickyadstv.com",
        ],
        paths: &[],
    },
    RuleCategory {
        id: "telemetry",
        label: "Vendor telemetry",
        description: "Third-party crash, error and application telemetry endpoints.",
        standard: true,
        strict: true,
        hosts: &[
            "app-measurement.com",
            "crashlytics.com",
            "bugsnag.com",
            "sentry.io",
            "newrelic.com",
            "nr-data.net",
            "datadoghq.com",
            "appcenter.ms",
            "instabug.com",
            "rollbar.com",
            "raygun.io",
            "airbrake.io",
            "honeybadger.io",
            "trackjs.com",
            "appsflyer.com",
            "adjust.com",
            "kochava.com",
            "branch.io",
            "statsig.com",
            "statsigapi.net",
            "countly.com",
        ],
        paths: &[],
    },
    RuleCategory {
        id: "social",
        label: "Social widgets",
        description: "Embedded social buttons, share counters and tracking pixels. Off in Standard because they sometimes replace page functionality; on in Strict.",
        standard: false,
        strict: true,
        hosts: &[
            "connect.facebook.net",
            "platform.twitter.com",
            "syndication.twitter.com",
            "addthis.com",
            "sharethis.com",
            "buttons.github.io",
            "platform.linkedin.com",
            "assets.pinterest.com",
            "widgets.pinterest.com",
            "addtoany.com",
            "shareaholic.com",
            "disqus.com",
            "disquscdn.com",
        ],
        paths: &[
            ("facebook.com", "/tr"),
            ("google.com", "/js/plusone"),
            ("apis.google.com", "/js/plusone"),
            ("twitter.com", "/intent"),
            ("linkedin.com", "/px"),
        ],
    },
];

/// The categories active under a config, in CATEGORIES order.
/// The four category flags a named blocking preset stands for. None for
/// "custom" (which uses the individual fields) or an unknown name.
pub fn preset_flags(preset: &str) -> Option<[bool; 4]> {
    match preset {
        "standard" => Some([
            CATEGORIES[0].standard,
            CATEGORIES[1].standard,
            CATEGORIES[2].standard,
            CATEGORIES[3].standard,
        ]),
        "strict" => Some([true, true, true, true]),
        _ => None,
    }
}

pub fn active_flags(config: &BlockingConfig) -> [bool; 4] {
    preset_flags(&config.preset).unwrap_or([
        config.block_trackers,
        config.block_ads,
        config.block_telemetry,
        config.block_social,
    ])
}

fn regex_escape_class(host: &str) -> String {
    // Only dots need escaping in our authored host list; a character class
    // keeps the generated JSON free of backslashes.
    host.replace('.', "[.]")
}

fn host_rule(host: &str) -> String {
    format!("^https?://([^/]+[.])?{}[:/]", regex_escape_class(host))
}

fn path_rule(host: &str, path: &str) -> String {
    let escaped_path = path.replace('.', "[.]");
    // WebKitGTK's content-filter parser does not support disjunctions: a
    // pattern such as `([?#/]|$)` is rejected ("Invalid or unsupported
    // regular expression"; WebKit logs "Disjunctions are not supported
    // yet"). An optional trailing class followed by `$` accepts the bare
    // path, a sub-path, query or fragment, and still refuses a URL that only
    // shares the prefix (/trash does not match /tr).
    format!(
        "^https?://([^/]+[.])?{}[:/]{}([?#/].*)?$",
        regex_escape_class(host),
        escaped_path
    )
}

/// Normalised host from user input: accepts a bare host, host:port or full
/// URL and returns the lowercase host, or None when it is not a plain host.
pub fn normalize_exception(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 253 {
        return None;
    }
    let host = if trimmed.contains("://") {
        let parsed = url::Url::parse(trimmed).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        parsed.host_str()?.to_ascii_lowercase()
    } else {
        let authority = trimmed.split(['/', '?', '#']).next().unwrap_or("");
        let without_port = if authority.starts_with('[') {
            authority.split(']').next()?.trim_start_matches('[')
        } else {
            authority.split(':').next().unwrap_or("")
        };
        without_port.trim_end_matches('.').to_ascii_lowercase()
    };
    if host.is_empty() || host.len() > 253 {
        return None;
    }
    let valid = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':'))
        && !host.starts_with('.')
        && !host.ends_with('.');
    valid.then_some(host)
}

/// Clean, de-duplicate and bound an exception list. Invalid entries are
/// dropped (the caller reports them from the patch validator).
pub fn normalize_exceptions(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in list {
        let Some(host) = normalize_exception(item) else {
            continue;
        };
        if !out.contains(&host) {
            out.push(host);
        }
        if out.len() >= MAX_EXCEPTIONS {
            break;
        }
    }
    out
}

/// Host of a URL, lowercase.
pub fn host_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    parsed.host_str().map(|host| host.to_ascii_lowercase())
}

/// True when a page host is covered by the exception list (exact host or a
/// subdomain of a listed host).
pub fn host_is_exempt(host: &str, exceptions: &[String]) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    exceptions.iter().any(|exception| {
        let exception = exception.trim_end_matches('.').to_ascii_lowercase();
        !exception.is_empty() && (host == exception || host.ends_with(&format!(".{exception}")))
    })
}

/// True when the filter must not be applied to a page at this URL.
pub fn is_exempt(url: &str, config: &BlockingConfig) -> bool {
    host_of(url).is_some_and(|host| host_is_exempt(&host, &config.exceptions))
}

/// The compiled plan for the current config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockingPlan {
    pub active: bool,
    /// Preset name this plan was built for (shown as the applied preset).
    pub preset: String,
    /// Hex FNV-1a fingerprint of the rule JSON (empty when inactive).
    pub fingerprint: String,
    pub rule_count: usize,
    /// Active category labels, for the settings page.
    pub categories: Vec<&'static str>,
    /// WebKit content-blocker JSON, or None when inactive.
    pub json: Option<String>,
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Build the WebKit content-blocker JSON for a config. Returns an inactive
/// plan when blocking is off or no category is selected.
pub fn build_plan(config: &BlockingConfig) -> BlockingPlan {
    if !config.enabled {
        return BlockingPlan {
            active: false,
            preset: config.preset.clone(),
            fingerprint: String::new(),
            rule_count: 0,
            categories: Vec::new(),
            json: None,
        };
    }
    let flags = active_flags(config);
    let mut rules: Vec<serde_json::Value> = Vec::new();
    let mut categories = Vec::new();
    for (index, category) in CATEGORIES.iter().enumerate() {
        if !flags[index] {
            continue;
        }
        categories.push(category.label);
        for host in category.hosts {
            rules.push(serde_json::json!({
                "trigger": { "url-filter": host_rule(host) },
                "action": { "type": "block" }
            }));
        }
        for (host, path) in category.paths {
            rules.push(serde_json::json!({
                "trigger": { "url-filter": path_rule(host, path) },
                "action": { "type": "block" }
            }));
        }
    }
    if rules.is_empty() {
        return BlockingPlan {
            active: false,
            preset: config.preset.clone(),
            fingerprint: String::new(),
            rule_count: 0,
            categories: Vec::new(),
            json: None,
        };
    }
    let json = serde_json::Value::Array(rules).to_string();
    let fingerprint = fnv1a_hex(json.as_bytes());
    BlockingPlan {
        rule_count: json.matches("url-filter").count(),
        active: true,
        preset: config.preset.clone(),
        fingerprint,
        categories,
        json: Some(json),
    }
}

/// Number of rules a category contributes.
pub fn category_rule_count(index: usize) -> usize {
    CATEGORIES
        .get(index)
        .map(|category| category.hosts.len() + category.paths.len())
        .unwrap_or(0)
}

/// Validate a blocking patch's preset name.
pub fn valid_preset(name: &str) -> bool {
    PRESETS.contains(&name)
}

/// Summary row for snapshots.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockingStatus {
    pub enabled: bool,
    pub preset: String,
    pub active: bool,
    pub fingerprint: String,
    pub rule_count: usize,
    pub categories: Vec<&'static str>,
    pub all_categories: Vec<CategoryInfo>,
    pub exceptions: Vec<String>,
    pub blocked_count_available: bool,
    pub note: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub rules: usize,
    pub active: bool,
}

pub fn status(config: &BlockingConfig) -> BlockingStatus {
    let plan = build_plan(config);
    let flags = active_flags(config);
    let all_categories = CATEGORIES
        .iter()
        .enumerate()
        .map(|(index, category)| CategoryInfo {
            id: category.id,
            label: category.label,
            description: category.description,
            rules: category_rule_count(index),
            active: config.enabled && flags[index],
        })
        .collect();
    BlockingStatus {
        enabled: config.enabled,
        preset: config.preset.clone(),
        active: plan.active,
        fingerprint: plan.fingerprint,
        rule_count: plan.rule_count,
        categories: plan.categories,
        all_categories,
        exceptions: config.exceptions.clone(),
        blocked_count_available: false,
        note: "Curated host lists bundled with Altrum: no list download, no automatic updates. This is not a comprehensive filter list. WebKitGTK does not report how many requests it blocked, so no blocked count is shown.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> BlockingConfig {
        BlockingConfig::default()
    }

    #[test]
    fn defaults_are_active_standard_with_valid_webkit_json() {
        let config = base();
        let plan = build_plan(&config);
        assert!(plan.active);
        assert_eq!(plan.categories.len(), 3);
        assert!(plan.rule_count >= 25);
        let parsed: serde_json::Value = serde_json::from_str(&plan.json.unwrap()).unwrap();
        let rules = parsed.as_array().unwrap();
        assert_eq!(rules.len(), plan.rule_count);
        for rule in rules {
            assert_eq!(rule["action"]["type"], "block");
            let filter = rule["trigger"]["url-filter"].as_str().unwrap();
            assert!(filter.starts_with("^https?://"), "{filter}");
            assert!(!filter.contains('\\'), "no backslashes needed: {filter}");
        }
        assert!(!plan.fingerprint.is_empty());
        assert_eq!(plan.fingerprint, build_plan(&config).fingerprint);
        assert!(!plan.categories.iter().any(|c| c.contains("Social")));
    }

    #[test]
    fn strict_adds_social_and_custom_uses_individual_toggles() {
        let mut config = base();
        config.preset = "strict".into();
        let strict = build_plan(&config);
        assert_eq!(strict.categories.len(), 4);
        assert!(strict.rule_count > build_plan(&base()).rule_count);

        config.preset = "custom".into();
        config.block_trackers = false;
        config.block_ads = false;
        config.block_telemetry = false;
        config.block_social = true;
        let custom = build_plan(&config);
        assert_eq!(custom.categories.len(), 1);
        assert!(custom.categories[0].contains("Social"));
        assert_ne!(custom.fingerprint, strict.fingerprint);

        config.block_social = false;
        let empty = build_plan(&config);
        assert!(!empty.active);
        assert!(empty.json.is_none());

        config.enabled = false;
        config.preset = "strict".into();
        let off = build_plan(&config);
        assert!(!off.active);
        assert_eq!(off.rule_count, 0);
    }

    #[test]
    fn presets_are_validated() {
        for good in ["standard", "strict", "custom"] {
            assert!(valid_preset(good));
        }
        for bad in ["", "Standard", "aggressive", "off"] {
            assert!(!valid_preset(bad), "{bad}");
        }
    }

    #[test]
    fn exceptions_normalize_and_match_subdomains_only() {
        assert_eq!(
            normalize_exception("HTTPS://Example.COM:8443/path?x=1"),
            Some("example.com".into())
        );
        assert_eq!(
            normalize_exception("  sub.example.org/abc "),
            Some("sub.example.org".into())
        );
        assert_eq!(
            normalize_exception("localhost:3000"),
            Some("localhost".into())
        );
        for bad in [
            "",
            "   ",
            "http://",
            "file:///etc/passwd",
            "exa mple.com",
            ".example.com",
        ] {
            assert_eq!(normalize_exception(bad), None, "{bad}");
        }
        let list = normalize_exceptions(&[
            "Example.com".into(),
            "https://example.com/".into(),
            "bad host".into(),
            "localhost".into(),
        ]);
        assert_eq!(
            list,
            vec!["example.com".to_string(), "localhost".to_string()]
        );
        assert!(host_is_exempt("example.com", &list));
        assert!(host_is_exempt("news.example.com", &list));
        assert!(host_is_exempt("localhost", &list));
        assert!(!host_is_exempt("notexample.com", &list));
        assert!(!host_is_exempt("example.com.evil.test", &list));
        let mut config = base();
        config.exceptions = list;
        assert!(is_exempt("https://news.example.com/story", &config));
        assert!(!is_exempt("https://other.test/", &config));
        assert!(!is_exempt("browser://settings/", &config));
    }

    #[test]
    fn rules_use_host_boundaries() {
        // The generated filter for example.invalid only matches the host or
        // its subdomains, by construction: the prefix ends with [: /] and the
        // suffix requires a subdomain dot.
        let rule = host_rule("google-analytics.com");
        assert_eq!(rule, "^https?://([^/]+[.])?google-analytics[.]com[:/]");
        let path = path_rule("facebook.com", "/tr");
        assert_eq!(
            path,
            "^https?://([^/]+[.])?facebook[.]com[:/]/tr([?#/].*)?$"
        );
        // A host that merely ends with the blocked name cannot match because
        // the optional subdomain part requires a literal dot after the prefix.
        let config = base();
        let json = build_plan(&config).json.unwrap();
        assert!(json.contains("google-analytics[.]com"));
        assert!(!json.contains("Example.COM"));
    }

    #[test]
    fn no_generated_rule_uses_a_disjunction_or_escape() {
        // WebKitGTK's content-filter parser rejects disjunctions outright
        // ("Disjunctions are not supported yet"); a filter containing `|`
        // fails to compile at runtime and silently protected nothing. Every
        // rule every preset can generate must stay in the supported subset.
        let mut config = base();
        let mut plans = vec![build_plan(&config)];
        config.preset = "strict".into();
        plans.push(build_plan(&config));
        config.preset = "custom".into();
        for mask in 1u8..16 {
            config.block_trackers = mask & 1 != 0;
            config.block_ads = mask & 2 != 0;
            config.block_telemetry = mask & 4 != 0;
            config.block_social = mask & 8 != 0;
            plans.push(build_plan(&config));
        }
        let mut saw_path_rule = false;
        for plan in plans {
            let Some(json) = plan.json else { continue };
            let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
            for rule in parsed.as_array().unwrap() {
                let filter = rule["trigger"]["url-filter"].as_str().unwrap();
                assert!(!filter.contains('|'), "disjunction in {filter}");
                assert!(!filter.contains('\\'), "backslash in {filter}");
                assert!(filter.starts_with("^https?://"), "{filter}");
                if filter.contains("/tr") || filter.contains("/js/plusone") {
                    saw_path_rule = true;
                    assert!(filter.ends_with("([?#/].*)?$"), "{filter}");
                }
            }
        }
        assert!(saw_path_rule, "the social path rules must be generated");
    }

    #[test]
    fn status_reports_limits_honestly() {
        let status = status(&base());
        assert!(status.active);
        assert!(!status.blocked_count_available);
        assert!(status.note.contains("no list download"));
        assert_eq!(status.all_categories.len(), 4);
        assert!(status.fingerprint.len() == 16);
    }

    #[test]
    fn bundled_host_lists_are_clean_substantial_and_not_overlapping() {
        // Phase 3.1 expanded the curated host lists. Guard their shape: every
        // entry is a plain lowercase host name, no host is listed twice across
        // categories, no host is already covered by a broader host rule in the
        // same category, and each category carries a useful number of hosts.
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for category in CATEGORIES {
            assert!(
                category.hosts.len() >= 12,
                "{} has only {} hosts",
                category.id,
                category.hosts.len()
            );
            for host in category.hosts {
                assert!(!host.is_empty() && host.len() <= 253, "{host}");
                assert_eq!(*host, host.to_ascii_lowercase(), "uppercase host {host}");
                assert!(host.contains('.'), "host without a dot: {host}");
                assert!(
                    host.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
                    "bad host {host}"
                );
                assert!(!host.starts_with('.') && !host.ends_with('.'), "{host}");
                assert!(seen.insert(host), "host {host} is listed twice");
                assert!(
                    !category
                        .hosts
                        .iter()
                        .any(|other| other != host && host.ends_with(&format!(".{other}"))),
                    "{host} is already covered by a broader rule in {}",
                    category.id
                );
            }
            for (host, path) in category.paths {
                assert!(
                    seen.contains(host) || normalize_exception(host).is_some(),
                    "{host}"
                );
                assert!(path.starts_with('/') && path.len() > 1, "{path}");
            }
        }
        // The Strict preset now compiles well over a hundred local rules.
        let mut strict = base();
        strict.preset = "strict".into();
        let plan = build_plan(&strict);
        assert!(plan.rule_count >= 100, "only {} rules", plan.rule_count);
        assert_eq!(
            plan.rule_count,
            CATEGORIES
                .iter()
                .map(|c| c.hosts.len() + c.paths.len())
                .sum::<usize>()
        );
        // The status note no longer implies comprehensive protection and says
        // plainly that nothing is downloaded or updated automatically.
        let status = status(&strict);
        assert!(status.note.contains("not a comprehensive filter list"));
        assert!(status.note.contains("no list download"));
    }
}
