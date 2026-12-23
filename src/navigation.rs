use url::Url;

const GOOGLE_SEARCH_BASE: &str = "https://www.google.com/search";

/// Converts user input from the command bar or start page into a navigable URL.
/// Non-URL queries always fall back to Google Search.
pub fn resolve_input(raw: &str) -> Option<String> {
    let input = raw.trim();
    if input.is_empty() {
        return None;
    }

    // Already has a valid scheme (http://, https://, file://, etc.)
    if let Ok(parsed) = Url::parse(input) {
        if matches!(parsed.scheme(), "http" | "https" | "file" | "about") {
            return Some(parsed.to_string());
        }
    }

    // Bare localhost or host:port (e.g. "localhost:3000", "127.0.0.1:8080")
    if looks_like_local_host(input) {
        return Some(format!("http://{input}"));
    }

    // Bare domain (e.g. "github.com", "accounts.google.com/signin")
    if looks_like_domain(input) {
        let candidate = format!("https://{input}");
        if let Ok(parsed) = Url::parse(&candidate) {
            return Some(parsed.to_string());
        }
    }

    // Everything else -> Google Search
    let mut search = Url::parse(GOOGLE_SEARCH_BASE).expect("valid Google search URL");
    search.query_pairs_mut().append_pair("q", input);
    Some(search.to_string())
}

fn looks_like_local_host(input: &str) -> bool {
    if input.contains(' ') {
        return false;
    }
    let host_part = input
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    host_part.eq_ignore_ascii_case("localhost") || host_part.parse::<std::net::IpAddr>().is_ok()
}

fn looks_like_domain(input: &str) -> bool {
    if input.contains(' ') || input.starts_with('.') || input.ends_with('.') {
        return false;
    }
    let host = input
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");

    let Some((_, tld)) = host.rsplit_once('.') else {
        return false;
    };

    !tld.is_empty()
        && tld.len() >= 2
        && tld.chars().all(|c| c.is_ascii_alphabetic())
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}
