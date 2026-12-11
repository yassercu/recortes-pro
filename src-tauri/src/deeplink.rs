//! Pure `guino://` deep-link parser.
//!
//! Supported shape: `guino://capture?mode=region|window|fullscreen|record|toolbar|settings`.
//! A missing `mode` falls back to `toolbar`, which is what the OS produces when the
//! protocol is opened without arguments.
//!
//! The legacy `recortes://` scheme from v0.1.0 is still accepted so browser shortcuts
//! created by the published extension keep working.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::actions::Action;

/// Primary scheme. `ñ` is not legal in a URL scheme, so the product name is transliterated.
pub const SCHEME: &str = "guino";
/// Scheme used by v0.1.0, kept as an alias for already-published shortcuts.
pub const LEGACY_SCHEME: &str = "recortes";

/// Window during which the same URL is treated as a duplicate of the previous dispatch.
///
/// The Windows deep-link plugin emits the same URL once per forwarding path (plugin init and
/// single-instance), so the shell guards against acting twice on a single user gesture.
pub const DEDUPE_WINDOW: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DeepLinkError {
    #[error("enlace vacío")]
    Empty,
    #[error("esquema no soportado: {0}")]
    WrongScheme(String),
    #[error("acción desconocida: {0}")]
    UnknownAction(String),
    #[error("modo desconocido: {0}")]
    UnknownMode(String),
}

/// Parses a deep link into the action it requests.
pub fn parse_deeplink(input: &str) -> Result<Action, DeepLinkError> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(DeepLinkError::Empty);
    }
    // Fragments are not meaningful for app actions.
    let raw = raw.split('#').next().unwrap_or(raw);

    let rest = strip_scheme(raw).ok_or_else(|| DeepLinkError::WrongScheme(scheme_of(raw)))?;
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, query),
        None => (rest, ""),
    };

    let host = path.trim_matches('/').split('/').next().unwrap_or("");
    let host = if host.is_empty() { "capture" } else { host };

    if !host.eq_ignore_ascii_case("capture") {
        return Err(DeepLinkError::UnknownAction(host.to_string()));
    }

    let mode = query_param(query, "mode").unwrap_or_else(|| "toolbar".to_string());
    Action::from_mode(&mode).ok_or(DeepLinkError::UnknownMode(mode))
}

/// True when `raw` starts with [`SCHEME`] or [`LEGACY_SCHEME`].
#[must_use]
pub fn has_scheme(raw: &str) -> bool {
    strip_scheme(raw).is_some()
}

fn strip_scheme(raw: &str) -> Option<&str> {
    let lower = raw.to_ascii_lowercase();
    for scheme in [SCHEME, LEGACY_SCHEME] {
        let with_slashes = format!("{scheme}://");
        if lower.starts_with(&with_slashes) {
            return Some(&raw[with_slashes.len()..]);
        }
        let bare = format!("{scheme}:");
        if lower.starts_with(&bare) {
            return Some(&raw[bare.len()..]);
        }
    }
    None
}

fn scheme_of(raw: &str) -> String {
    raw.split_once(':').map_or_else(|| raw.to_string(), |(scheme, _)| scheme.to_string())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        if !name.eq_ignore_ascii_case(key) || value.is_empty() {
            return None;
        }
        // RFC 3986 allows percent-encoding inside a query value, so decode before using it.
        let decoded = percent_encoding::percent_decode_str(value).decode_utf8().ok()?;
        (!decoded.is_empty()).then(|| decoded.into_owned())
    })
}

/// Remembers the last dispatched URL so a duplicated notification is only acted on once.
#[derive(Debug, Default)]
pub struct DedupeGuard {
    last: Mutex<Option<(String, Instant)>>,
}

impl DedupeGuard {
    /// Returns `true` when `url` must be dispatched; `false` for a repeat within
    /// [`DEDUPE_WINDOW`]. `now` is injected so the behaviour is testable.
    #[must_use]
    pub fn should_dispatch(&self, url: &str, now: Instant) -> bool {
        let Ok(mut last) = self.last.lock() else {
            // A poisoned guard must not swallow user actions.
            return true;
        };
        if let Some((previous, at)) = last.as_ref() {
            if previous == url && now.saturating_duration_since(*at) < DEDUPE_WINDOW {
                return false;
            }
        }
        *last = Some((url.to_string(), now));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_mode() {
        let cases = [
            ("guino://capture?mode=region", Action::CaptureRegion),
            ("guino://capture?mode=window", Action::CaptureWindow),
            ("guino://capture?mode=fullscreen", Action::CaptureFullscreen),
            ("guino://capture?mode=record", Action::ToggleRecording),
            ("guino://capture?mode=toolbar", Action::ShowToolbar),
            ("guino://capture?mode=settings", Action::OpenSettings),
        ];
        for (url, expected) in cases {
            assert_eq!(parse_deeplink(url), Ok(expected), "url: {url}");
        }
    }

    #[test]
    fn accepts_legacy_recortes_scheme() {
        let cases = [
            ("recortes://capture?mode=region", Action::CaptureRegion),
            ("recortes://capture?mode=window", Action::CaptureWindow),
            ("recortes://capture?mode=fullscreen", Action::CaptureFullscreen),
            ("recortes://capture?mode=record", Action::ToggleRecording),
            ("recortes://capture", Action::ShowToolbar),
            ("recortes:capture?mode=settings", Action::OpenSettings),
            ("RECORTES://Capture?MODE=REGION", Action::CaptureRegion),
        ];
        for (url, expected) in cases {
            assert_eq!(parse_deeplink(url), Ok(expected), "url: {url}");
        }
    }

    #[test]
    fn has_scheme_matches_both_schemes() {
        assert!(has_scheme("guino://capture?mode=region"));
        assert!(has_scheme("GUINO:capture"));
        assert!(has_scheme("recortes://capture?mode=region"));
        assert!(!has_scheme("https://example.com"));
        assert!(!has_scheme(""));
    }

    #[test]
    fn accepts_extra_params_and_trailing_slash() {
        assert_eq!(
            parse_deeplink("guino://capture/?foo=1&mode=window&bar=2"),
            Ok(Action::CaptureWindow)
        );
    }

    #[test]
    fn mode_is_case_insensitive() {
        assert_eq!(parse_deeplink("guino://capture?mode=REGION"), Ok(Action::CaptureRegion));
    }

    #[test]
    fn missing_mode_defaults_to_toolbar() {
        assert_eq!(parse_deeplink("guino://capture"), Ok(Action::ShowToolbar));
        assert_eq!(parse_deeplink("guino://"), Ok(Action::ShowToolbar));
    }

    #[test]
    fn tolerates_omitted_slashes() {
        assert_eq!(parse_deeplink("guino:capture?mode=fullscreen"), Ok(Action::CaptureFullscreen));
    }

    #[test]
    fn rejects_foreign_scheme() {
        assert_eq!(
            parse_deeplink("https://capture?mode=region"),
            Err(DeepLinkError::WrongScheme("https".into()))
        );
    }

    #[test]
    fn rejects_unknown_action() {
        assert_eq!(
            parse_deeplink("guino://editor?mode=region"),
            Err(DeepLinkError::UnknownAction("editor".into()))
        );
    }

    #[test]
    fn rejects_unknown_mode() {
        assert_eq!(
            parse_deeplink("guino://capture?mode=gif"),
            Err(DeepLinkError::UnknownMode("gif".into()))
        );
    }

    #[test]
    fn ignores_fragment() {
        assert_eq!(parse_deeplink("guino://capture?mode=region#top"), Ok(Action::CaptureRegion));
    }

    #[test]
    fn rejects_empty_input() {
        assert_eq!(parse_deeplink("   "), Err(DeepLinkError::Empty));
    }

    #[test]
    fn accepts_uppercase_scheme_host_and_mode() {
        assert_eq!(
            parse_deeplink("GUINO://Capture?mode=REGION"),
            Ok(Action::CaptureRegion)
        );
        assert_eq!(
            parse_deeplink("Guino:Capture?MODE=Settings"),
            Ok(Action::OpenSettings)
        );
    }

    #[test]
    fn empty_or_bare_mode_falls_back_to_toolbar() {
        assert_eq!(parse_deeplink("guino://capture?mode="), Ok(Action::ShowToolbar));
        assert_eq!(parse_deeplink("guino://capture?foo=1&mode"), Ok(Action::ShowToolbar));
        assert_eq!(parse_deeplink("guino://capture?mode=&mode="), Ok(Action::ShowToolbar));
    }

    #[test]
    fn first_mode_param_wins_and_later_ones_are_ignored() {
        assert_eq!(
            parse_deeplink("guino://capture?mode=region&mode=record"),
            Ok(Action::CaptureRegion)
        );
    }

    #[test]
    fn mode_is_trimmed_before_lookup() {
        assert_eq!(
            parse_deeplink("guino://capture?mode= region "),
            Ok(Action::CaptureRegion)
        );
    }

    /// RFC 3986 allows (and recommends) percent-encoding inside a query value.
    #[test]
    fn decodes_percent_encoded_mode() {
        assert_eq!(
            parse_deeplink("guino://capture?mode=reg%69on"),
            Ok(Action::CaptureRegion)
        );
        assert_eq!(
            parse_deeplink("guino://capture?mode=%77indow"),
            Ok(Action::CaptureWindow)
        );
        assert_eq!(
            parse_deeplink("guino://capture?mode=full%73creen"),
            Ok(Action::CaptureFullscreen)
        );
    }

    #[test]
    fn percent_encoded_keys_stay_ignored() {
        // Only the value is decoded, so an encoded key does not become `mode`.
        assert_eq!(
            parse_deeplink("guino://capture?m%6fde=region"),
            Ok(Action::ShowToolbar)
        );
    }

    #[test]
    fn duplicate_dispatch_within_the_window_is_ignored() {
        let guard = DedupeGuard::default();
        let start = Instant::now();
        let url = "guino://capture?mode=fullscreen";

        assert!(guard.should_dispatch(url, start));
        assert!(!guard.should_dispatch(url, start + Duration::from_millis(10)));
        assert!(!guard.should_dispatch(url, start + Duration::from_millis(1499)));
        assert!(guard.should_dispatch(url, start + DEDUPE_WINDOW));
    }

    #[test]
    fn different_urls_are_dispatched_even_in_the_same_instant() {
        let guard = DedupeGuard::default();
        let now = Instant::now();

        assert!(guard.should_dispatch("guino://capture?mode=region", now));
        assert!(guard.should_dispatch("guino://capture?mode=record", now));
        // The previous URL is no longer "the last one", so it dispatches again.
        assert!(guard.should_dispatch("guino://capture?mode=region", now));
    }
}
