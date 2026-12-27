//! The site the app shows, and which addresses belong inside the app.

use url::Url;

pub const HOME: &str = "https://claude.ai/";

/// Sign-in pages that open in a window of the app, so the session ends up here.
const SIGN_IN_HOSTS: &[&str] =
    &["accounts.google.com", "accounts.youtube.com", "appleid.apple.com", "login.microsoftonline.com"];

/// Hosts that serve artifacts and other embedded content of claude.ai.
const CONTENT_DOMAINS: &[&str] = &["claudeusercontent.com", "claudemcpcontent.com"];

/// How a page asks for an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// The user clicked a link.
    Link,
    /// The page wants a new window.
    Window,
    /// A redirect, form, script or embedded frame. Single sign-on works this way.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    App,
    /// The user's own browser (or mail app and the like).
    Outside,
    Nowhere,
}

#[derive(Clone, Debug)]
pub struct Site {
    home: Url,
}

impl Site {
    /// `home` is the address of the start page; tests use a local server.
    pub fn new(home: &str) -> Result<Site, url::ParseError> {
        Ok(Site { home: Url::parse(home)? })
    }

    pub fn home(&self) -> &str {
        self.home.as_str()
    }

    pub fn new_chat(&self) -> String {
        self.home.join("new").map(String::from).unwrap_or_default()
    }

    /// Whether `address` is a page of the site itself. Only such pages may use the microphone.
    pub fn owns(&self, address: &str) -> bool {
        Url::parse(address).is_ok_and(|u| u.origin() == self.home.origin())
    }

    pub fn place(&self, address: &str, request: Request) -> Place {
        // An empty window, which the site fills or sends to a sign-in page later.
        if address.is_empty() {
            return Place::App;
        }
        let Ok(url) = Url::parse(address) else { return Place::Nowhere };
        match url.scheme() {
            "http" | "https" => {
                if request == Request::Other || self.belongs(&url) {
                    Place::App
                } else {
                    Place::Outside
                }
            }
            "about" | "blob" | "data" => Place::App,
            "mailto" | "tel" => Place::Outside,
            _ => Place::Nowhere,
        }
    }

    fn belongs(&self, url: &Url) -> bool {
        let host = url.host_str().unwrap_or_default();
        url.origin() == self.home.origin()
            || url.scheme() == "https"
                && (SIGN_IN_HOSTS.contains(&host) || CONTENT_DOMAINS.iter().any(|d| is_within(host, d)))
    }

    /// The host to show in the header bar: none on the site itself, so a page from anywhere
    /// else (single sign-on, say) is always recognisable.
    pub fn foreign_host(&self, address: &str) -> Option<String> {
        let url = Url::parse(address).ok()?;
        if url.origin() == self.home.origin() { None } else { url.host_str().map(String::from) }
    }
}

fn is_within(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// The page title without the site's own name, which the window already shows.
pub fn chat_title(page_title: &str) -> &str {
    let title = page_title.trim();
    let Some(rest) = title.strip_suffix("Claude").map(str::trim_end) else { return title };
    if rest.is_empty() { rest } else { rest.strip_suffix(['-', '|', '\\']).map_or(title, str::trim_end) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site {
        Site::new(HOME).unwrap()
    }

    #[test]
    fn addresses_of_the_site() {
        assert_eq!(site().home(), "https://claude.ai/");
        assert_eq!(site().new_chat(), "https://claude.ai/new");
        assert!(Site::new("nonsense").is_err());
    }

    #[test]
    fn only_the_site_itself_is_owned() {
        assert!(site().owns("https://claude.ai/chat/1"));
        for other in ["http://claude.ai/", "https://claude.ai.evil.example/", "https://x.claude.ai/", "nonsense"] {
            assert!(!site().owns(other), "{other}");
        }
    }

    #[test]
    fn site_and_sign_in_pages_stay_in_the_app() {
        for request in [Request::Link, Request::Window, Request::Other] {
            for address in [
                "https://claude.ai/settings",
                "https://accounts.google.com/o/oauth2/auth?x=1",
                "https://appleid.apple.com/auth",
                "https://claudeusercontent.com/",
                "https://www.claudeusercontent.com/a",
                "about:blank",
                "blob:https://claude.ai/123",
                "data:text/plain,hi",
            ] {
                assert_eq!(site().place(address, request), Place::App, "{address} {request:?}");
            }
        }
    }

    #[test]
    fn other_links_go_to_the_browser() {
        for address in [
            "https://example.com/",
            "http://example.com/",
            "http://accounts.google.com/",
            "https://evilclaudeusercontent.com/",
            "https://claude.ai.evil.example/",
            "mailto:someone@example.com",
            "tel:123",
        ] {
            assert_eq!(site().place(address, Request::Link), Place::Outside, "{address}");
            assert_eq!(site().place(address, Request::Window), Place::Outside, "{address}");
        }
    }

    #[test]
    fn redirects_stay_so_single_sign_on_works() {
        assert_eq!(site().place("https://sso.example.com/", Request::Other), Place::App);
    }

    #[test]
    fn dangerous_or_broken_addresses_go_nowhere() {
        for address in ["file:///etc/passwd", "claude://x", "javascript:alert(1)", "nonsense"] {
            assert_eq!(site().place(address, Request::Link), Place::Nowhere, "{address}");
            assert_eq!(site().place(address, Request::Other), Place::Nowhere, "{address}");
        }
    }

    #[test]
    fn an_empty_window_stays_in_the_app() {
        assert_eq!(site().place("", Request::Window), Place::App);
    }

    #[test]
    fn foreign_hosts_are_named() {
        assert_eq!(site().foreign_host("https://claude.ai/new"), None);
        assert_eq!(site().foreign_host("https://sso.example.com/x"), Some("sso.example.com".into()));
        assert_eq!(site().foreign_host("about:blank"), None);
        assert_eq!(site().foreign_host("nonsense"), None);
    }

    #[test]
    fn titles_lose_the_site_name() {
        assert_eq!(chat_title("Papaya facts - Claude"), "Papaya facts");
        assert_eq!(chat_title("Papaya \\ Claude"), "Papaya");
        assert_eq!(chat_title("Claude"), "");
        assert_eq!(chat_title("Ask Claude"), "Ask Claude");
        assert_eq!(chat_title(" Who is Claude? "), "Who is Claude?");
    }
}
