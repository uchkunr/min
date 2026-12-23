use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, SystemTime};

#[cfg(windows)]
const FILTER_HOST: &str = "adguardteam.github.io";
#[cfg(windows)]
const FILTER_PATH: &str = "/AdGuardSDNSFilter/Filters/filter.txt";
#[cfg(windows)]
const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// Domains that must never be blocked so auth, SSO, OAuth, and anti-bot checks keep working.
const AUTH_SAFE_DOMAINS: &[&str] = &[
    "accounts.google.com",
    "oauth2.googleapis.com",
    "identitytoolkit.googleapis.com",
    "apis.google.com",
    "appleid.apple.com",
    "login.microsoftonline.com",
    "login.live.com",
    "github.com",
    "gitlab.com",
    "auth0.com",
    "clerk.com",
    "clerk.dev",
    "supabase.co",
    "firebaseapp.com",
    "recaptcha.net",
    "challenges.cloudflare.com",
    "hcaptcha.com",
];

/// Instant fallback list used on cold start before the cached/remote AdGuard DNS filter loads.
const BUILTIN_BLOCKLIST: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "tpc.googlesyndication.com",
    "taboola.com",
    "outbrain.com",
    "popads.net",
    "popcash.net",
    "propellerads.com",
    "adsterra.com",
    "exoclick.com",
    "mgid.com",
    "revcontent.com",
    "criteo.com",
    "criteo.net",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "adnxs.com",
    "casalemedia.com",
    "adsrvr.org",
    "advertising.com",
    "amazon-adsystem.com",
    "scorecardresearch.com",
    "quantserve.com",
    "moatads.com",
    "zedo.com",
    "media.net",
    "serving-sys.com",
    "bidswitch.net",
    "smartadserver.com",
    "teads.tv",
    "sharethrough.com",
    "triplelift.com",
    "indexww.com",
    "spotxchange.com",
    "lijit.com",
    "adform.net",
    "adroll.com",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "mc.yandex.ru",
    "an.yandex.ru",
    "ads.yahoo.com",
    "ads.twitter.com",
    "ads.linkedin.com",
    "ads.pinterest.com",
    "ads.reddit.com",
    "ads.tiktok.com",
    "analytics.tiktok.com",
    "bat.bing.com",
    "ad.mail.ru",
    "top-fwz1.mail.ru",
];

#[derive(Default)]
struct FilterRules {
    blocked: HashSet<String>,
    allowed: HashSet<String>,
}

impl FilterRules {
    fn from_builtin() -> Self {
        let blocked = BUILTIN_BLOCKLIST
            .iter()
            .map(|d| (*d).to_string())
            .collect();
        Self {
            blocked,
            allowed: HashSet::new(),
        }
    }

    fn matches(&self, host: &str) -> bool {
        if is_local_or_auth_safe(host) {
            return false;
        }
        if matches_domain_suffix(&self.allowed, host) {
            return false;
        }
        matches_domain_suffix(&self.blocked, host)
    }
}

#[derive(Clone)]
pub struct AdBlocker {
    rules: Arc<RwLock<FilterRules>>,
}

impl AdBlocker {
    pub fn new(cache_path: PathBuf) -> Self {
        let rules = Arc::new(RwLock::new(FilterRules::from_builtin()));
        let bg_rules = Arc::clone(&rules);

        thread::spawn(move || {
            load_and_refresh_filter(cache_path, bg_rules);
        });

        Self { rules }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn is_blocked(&self, uri: &str) -> bool {
        let Ok(parsed) = url::Url::parse(uri) else {
            return false;
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            return false;
        }
        let Some(raw_host) = parsed.host_str() else {
            return false;
        };
        let host = raw_host.trim_end_matches('.').to_ascii_lowercase();
        let Ok(rules) = self.rules.read() else {
            return false;
        };
        rules.matches(&host)
    }
}

fn is_local_or_auth_safe(host: &str) -> bool {
    if host == "localhost" || host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    AUTH_SAFE_DOMAINS
        .iter()
        .any(|safe| host == *safe || host.ends_with(&format!(".{safe}")))
}

fn matches_domain_suffix(set: &HashSet<String>, host: &str) -> bool {
    let mut current = host;
    loop {
        if set.contains(current) {
            return true;
        }
        let Some((_, rest)) = current.split_once('.') else {
            return false;
        };
        current = rest;
    }
}

fn parse_filter_list(text: &str) -> FilterRules {
    let mut rules = FilterRules::from_builtin();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with('!')
            || line.starts_with('#')
            || line.starts_with('[')
            || line.contains("##")
            || line.contains("#@#")
        {
            continue;
        }

        // AdGuard exception rule: @@||example.com^
        if let Some(rest) = line.strip_prefix("@@||") {
            if let Some(domain) = parse_adguard_domain(rest) {
                rules.allowed.insert(domain);
            }
            continue;
        }

        // Standard AdGuard domain rule: ||example.com^
        if let Some(rest) = line.strip_prefix("||") {
            if let Some(domain) = parse_adguard_domain(rest) {
                rules.blocked.insert(domain);
            }
            continue;
        }

        // Hosts-style rule: 0.0.0.0 example.com or 127.0.0.1 example.com
        if let Some(rest) = line
            .strip_prefix("0.0.0.0 ")
            .or_else(|| line.strip_prefix("127.0.0.1 "))
        {
            let domain = rest.split_whitespace().next().unwrap_or("");
            if is_valid_domain(domain) {
                rules.blocked.insert(domain.to_ascii_lowercase());
            }
        }
    }

    rules
}

fn parse_adguard_domain(rest: &str) -> Option<String> {
    let (domain_part, opts) = match rest.split_once('^') {
        Some((d, tail)) => (d, tail),
        None => return None,
    };

    // Skip path/wildcard/regex rules to keep matching exact and avoid over-blocking.
    if domain_part.contains('/') || domain_part.contains('*') {
        return None;
    }

    // Skip rules scoped to specific modifiers we do not evaluate (e.g. $domain=..., $denyallow=...).
    let opts = opts.trim();
    if !opts.is_empty()
        && opts != "$important"
        && opts != "$all"
        && opts != "$document"
        && opts != "$third-party"
    {
        return None;
    }

    if is_valid_domain(domain_part) {
        Some(domain_part.to_ascii_lowercase())
    } else {
        None
    }
}

fn is_valid_domain(s: &str) -> bool {
    !s.is_empty()
        && s.contains('.')
        && !s.starts_with('.')
        && !s.ends_with('.')
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

fn load_and_refresh_filter(cache_path: PathBuf, target: Arc<RwLock<FilterRules>>) {
    if let Ok(cached) = std::fs::read_to_string(&cache_path) {
        let parsed = parse_filter_list(&cached);
        if parsed.blocked.len() > BUILTIN_BLOCKLIST.len() {
            if let Ok(mut guard) = target.write() {
                *guard = parsed;
            }
        }
    }

    if !needs_refresh(&cache_path) {
        return;
    }

    if let Some(downloaded) = download_adguard_filter() {
        let parsed = parse_filter_list(&downloaded);
        if parsed.blocked.len() > BUILTIN_BLOCKLIST.len() {
            if let Some(parent) = cache_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&cache_path, downloaded);
            if let Ok(mut guard) = target.write() {
                *guard = parsed;
            }
        }
    }
}

#[cfg(windows)]
fn needs_refresh(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return true;
    };
    let Ok(modified) = meta.modified() else {
        return true;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age >= CACHE_TTL)
        .unwrap_or(true)
}

#[cfg(not(windows))]
fn needs_refresh(_path: &Path) -> bool {
    false
}

#[cfg(windows)]
fn download_adguard_filter() -> Option<String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    };

    let agent = HSTRING::from("min-browser/0.1");
    let host = HSTRING::from(FILTER_HOST);
    let path = HSTRING::from(FILTER_PATH);
    let verb = HSTRING::from("GET");
    let mut body = Vec::with_capacity(256 * 1024);

    unsafe {
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(session, 4000, 4000, 5000, 10000);

        let connect = WinHttpConnect(session, PCWSTR(host.as_ptr()), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let request = WinHttpOpenRequest(
            connect,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return None;
        }

        let ok = WinHttpSendRequest(request, None, None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(request, std::ptr::null_mut()).is_ok();

        if ok {
            let mut available: u32 = 0;
            while WinHttpQueryDataAvailable(request, &mut available).is_ok() && available > 0 {
                let to_read = available.min(16 * 1024);
                let mut buf = vec![0u8; to_read as usize];
                let mut read: u32 = 0;
                if WinHttpReadData(request, buf.as_mut_ptr() as *mut _, to_read, &mut read)
                    .is_err()
                    || read == 0
                {
                    break;
                }
                buf.truncate(read as usize);
                body.extend_from_slice(&buf);
                // Guard against unexpectedly huge payloads (AdGuard DNS filter is ~1-2 MB).
                if body.len() > 8 * 1024 * 1024 {
                    break;
                }
            }
        }

        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);
    }

    if body.is_empty() {
        None
    } else {
        String::from_utf8(body).ok()
    }
}

#[cfg(not(windows))]
fn download_adguard_filter() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adguard_block_and_allow_rules() {
        let sample = "\
! comment
||ads.example.com^
@@||safe.ads.example.com^
||tracker.test^$important
||ignored.example.com/path^
||scoped.example.com^$domain=foo.com
0.0.0.0 hosts-ad.example.org
";
        let rules = parse_filter_list(sample);
        assert!(rules.matches("ads.example.com"));
        assert!(rules.matches("sub.ads.example.com"));
        assert!(!rules.matches("safe.ads.example.com"));
        assert!(rules.matches("tracker.test"));
        assert!(!rules.matches("ignored.example.com"));
        assert!(!rules.matches("scoped.example.com"));
        assert!(rules.matches("hosts-ad.example.org"));
    }

    #[test]
    fn protects_auth_and_localhost() {
        let rules = FilterRules::from_builtin();
        assert!(!rules.matches("accounts.google.com"));
        assert!(!rules.matches("github.com"));
        assert!(!rules.matches("localhost"));
        assert!(!rules.matches("127.0.0.1"));
        assert!(rules.matches("pagead2.googlesyndication.com"));
        assert!(rules.matches("doubleclick.net"));
    }
}
