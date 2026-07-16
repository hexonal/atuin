//! General-purpose URL utilities.

use ::url::Url;
use thiserror::Error;

/// The URL is a "cannot-be-a-base" URL (e.g. `mailto:` or `data:`) with no
/// hierarchical path, so [`UrlAppendExt::append`] has nothing to append to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("URL cannot be a base: it has no hierarchical path to append segments to")]
pub struct NonSplittableUrlError;

/// Returns whether every byte of `path` is safe to place in a URL path *without*
/// percent-encoding: an RFC 3986 *unreserved* character (`A-Z a-z 0-9 - . _ ~`)
/// or a `/` segment separator.
///
/// This is a `const fn` so it can run at compile time — that is how
/// [`UrlPathStr`] validates a static path.
#[must_use]
pub const fn is_url_safe_raw_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !matches!(
            bytes[i],
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/'
        ) {
            return false;
        }
        i += 1;
    }
    true
}

/// A `'static` URL path proven to contain only characters that need no
/// percent-encoding (RFC 3986 unreserved characters and `/` separators).
///
/// Construct one with the [`url_path!`](crate::url_path) macro, which validates
/// the literal **at compile time**. Because the only way to obtain a
/// `UrlPathStr` is through that validated path, [`UrlAppendExt::append_path`]
/// needs no runtime checks — the guarantee lives in the type.
///
/// ```
/// use atuin_common::url_path;
/// let path = url_path!("api/v0/me");
/// assert_eq!(path.as_str(), "api/v0/me");
/// ```
#[derive(Debug, Clone, Copy)]
pub struct UrlPathStr(&'static str);

impl UrlPathStr {
    /// Validates `path` and wraps it. Implementation detail of
    /// [`url_path!`](crate::url_path) — which invokes it in a `const` context so
    /// invalid characters are a **compile error**. Panics if `path` is not
    /// URL-safe.
    #[doc(hidden)]
    #[must_use]
    pub const fn new(path: &'static str) -> Self {
        assert!(
            is_url_safe_raw_path(path),
            "url_path!: a URL path may contain only unreserved characters and '/'"
        );
        Self(path)
    }

    /// The validated path string.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

/// Build a [`UrlPathStr`] from a string literal, validating **at compile time**
/// that it contains only characters that need no percent-encoding (RFC 3986
/// unreserved characters and `/` separators).
///
/// ```
/// use atuin_common::{url_path, url::UrlAppendExt};
///
/// let base = url::Url::parse("https://host.example/atuin").unwrap();
/// let url = base.append_path(url_path!("api/v0/me")).unwrap();
/// assert_eq!(url.as_str(), "https://host.example/atuin/api/v0/me");
/// ```
///
/// A path that would need escaping fails to compile:
///
/// ```compile_fail
/// let _ = atuin_common::url_path!("a b");   // space is not URL-safe
/// ```
///
/// A non-literal (runtime string) fails to compile too — only const strings are
/// accepted:
///
/// ```compile_fail
/// let dynamic = String::from("api");
/// let _ = atuin_common::url_path!(&dynamic);
/// ```
#[macro_export]
macro_rules! url_path {
    ($path:literal $(,)?) => {
        const { $crate::url::UrlPathStr::new($path) }
    };
}

/// Extension methods for [`Url`].
pub trait UrlAppendExt {
    /// Append `segment` onto this URL as a **single** percent-encoded path
    /// segment, preserving any path prefix already present. Chain calls to build
    /// a multi-segment path: `base.append("api")?.append("v0")?.append("me")?`.
    ///
    /// The whole argument is one segment: a `/` inside it is percent-encoded
    /// (to `%2F`) rather than treated as a separator, so an untrusted value can
    /// never inject extra path segments or traverse the path. `.` and `..`
    /// segments are inert (they append nothing), so they can't escape the base
    /// either.
    ///
    /// Unlike [`Url::join`] — which does RFC 3986 relative-reference resolution
    /// — this never replaces the base's last segment or resets to the root, so
    /// it round-trips a base that is itself hosted under a path prefix:
    ///
    /// ```
    /// use atuin_common::url::UrlAppendExt;
    ///
    /// let base = url::Url::parse("https://host.example/atuin").unwrap();
    ///
    /// // One call appends one segment; chain for a multi-segment path.
    /// let url = base.append("api")?.append("v0")?.append("me")?;
    /// assert_eq!(url.as_str(), "https://host.example/atuin/api/v0/me");
    ///
    /// // A `/` in the argument is encoded — the value stays a single segment:
    /// assert_eq!(base.append("a/b")?.as_str(), "https://host.example/atuin/a%2Fb");
    ///
    /// // `Url::join` would instead drop the `/atuin` prefix entirely:
    /// assert_eq!(base.join("api").unwrap().as_str(), "https://host.example/api");
    /// # Ok::<(), atuin_common::url::NonSplittableUrlError>(())
    /// ```
    ///
    /// That prefix case is a supported deployment: the Atuin sync/hub server can
    /// be mounted under a URL path prefix (its `path` setting nests every
    /// route), with clients pointing at e.g. `https://host.example/atuin`.
    ///
    /// # Errors
    ///
    /// Returns [`NonSplittableUrlError`] only if the URL "cannot be a base" —
    /// e.g. `mailto:` or `data:` URLs, which have no hierarchical path to append
    /// to. This mirrors the failure condition of [`Url::path_segments_mut`]; for
    /// any `http` or `https` URL it always succeeds.
    fn append(&self, segment: impl AsRef<str>) -> Result<Url, NonSplittableUrlError>;

    /// Append a fixed, multi-segment [`UrlPathStr`] where `/` characters are
    /// segment separators. Because the path is compile-time-validated as
    /// URL-safe, nothing here is percent-encoded — `url_path!("api/v0/me")`
    /// lands as `/api/v0/me`.
    ///
    /// This is the multi-segment counterpart to [`append`](UrlAppendExt::append)
    /// (which takes a single, possibly-dynamic segment and encodes it). Build
    /// the argument with the [`url_path!`](crate::url_path) macro.
    ///
    /// # Errors
    ///
    /// As [`append`](UrlAppendExt::append).
    fn append_path(&self, path: UrlPathStr) -> Result<Url, NonSplittableUrlError>;
}

impl UrlAppendExt for Url {
    fn append(&self, segment: impl AsRef<str>) -> Result<Url, NonSplittableUrlError> {
        let mut url = self.clone();
        url.path_segments_mut()
            .map_err(|()| NonSplittableUrlError)?
            // A trailing slash on the base is a trailing empty segment; drop it
            // so appending can't produce a `//`. `push` percent-encodes the
            // whole segment (including any `/`), so it lands as exactly one
            // segment.
            .pop_if_empty()
            .push(segment.as_ref());
        Ok(url)
    }

    fn append_path(&self, path: UrlPathStr) -> Result<Url, NonSplittableUrlError> {
        let mut url = self.clone();
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|()| NonSplittableUrlError)?;
            segments.pop_if_empty();
            // The path is URL-safe by construction, so `push` (which
            // percent-encodes) leaves each segment untouched.
            for segment in path.as_str().split('/').filter(|s| !s.is_empty()) {
                segments.push(segment);
            }
        }
        Ok(url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use rstest::rstest;

    fn parse(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[rstest]
    // One call appends exactly one segment onto a host-only base.
    #[case("https://api.atuin.sh", "me", "https://api.atuin.sh/me")]
    #[case("https://api.atuin.sh/", "me", "https://api.atuin.sh/me")]
    // A path prefix on the base is preserved, with or without a trailing slash.
    #[case("https://host.example/atuin", "api", "https://host.example/atuin/api")]
    #[case("https://host.example/atuin/", "api", "https://host.example/atuin/api")]
    // The whole argument is ONE segment: `/` is encoded, not a separator — so a
    // value can't inject extra segments or traverse the path.
    #[case("https://h.example", "a/b", "https://h.example/a%2Fb")]
    #[case(
        "https://h.example/x",
        "../../etc",
        "https://h.example/x/..%2F..%2Fetc"
    )]
    // Other characters that would break a URL are percent-encoded too.
    #[case("https://h.example", "john doe", "https://h.example/john%20doe")]
    #[case("https://h.example", "a?b#c", "https://h.example/a%3Fb%23c")]
    // A port is preserved.
    #[case("https://h.example:8443/x", "y", "https://h.example:8443/x/y")]
    // A lone `.` or `..` segment is inert — it appends nothing and cannot escape.
    #[case("https://host.example/atuin", ".", "https://host.example/atuin")]
    #[case("https://host.example/atuin", "..", "https://host.example/atuin")]
    fn append_cases(#[case] base: &str, #[case] segment: &str, #[case] expected: &str) {
        assert_eq!(parse(base).append(segment).unwrap().as_str(), expected);
    }

    #[test]
    fn chaining_builds_a_multi_segment_path() {
        let url = parse("https://host.example/atuin")
            .append("api")
            .unwrap()
            .append("v0")
            .unwrap()
            .append("me")
            .unwrap();
        assert_eq!(url.as_str(), "https://host.example/atuin/api/v0/me");
    }

    #[rstest]
    #[case("mailto:someone@example.com")]
    #[case("data:text/plain,hello")]
    #[case("tel:+123456789")]
    fn cannot_be_a_base_is_err(#[case] base: &str) {
        assert_eq!(parse(base).append("anything"), Err(NonSplittableUrlError));
    }

    #[test]
    fn accepts_str_and_string() {
        let base = parse("https://h.example");
        let owned = String::from("me");
        // Exercises the `impl AsRef<str>` bound for both &str and String.
        assert_eq!(base.append("me").unwrap(), base.append(&owned).unwrap());
        assert_eq!(base.append(owned).unwrap().as_str(), "https://h.example/me");
    }

    // ---- UrlPathStr / append_path -------------------------------------------

    #[rstest]
    // Unreserved characters and `/` are safe.
    #[case("api/v0/me", true)]
    #[case("a-b_c.d~e/f", true)]
    #[case("", true)]
    // Anything requiring escaping is rejected.
    #[case("a b", false)] // space
    #[case("a?b", false)] // query delimiter
    #[case("a%20b", false)] // already-encoded (`%` is not unreserved)
    #[case("a@b", false)] // `@` is not unreserved
    #[case("café", false)] // non-ASCII
    fn url_safe_validator(#[case] s: &str, #[case] expected: bool) {
        assert_eq!(is_url_safe_raw_path(s), expected);
    }

    #[test]
    fn url_path_macro_validates_at_compile_time() {
        // Only compiles because the validation is a `const fn` evaluated in the
        // `const` block the macro expands to.
        let path = url_path!("api/v0/me");
        assert_eq!(path.as_str(), "api/v0/me");
    }

    #[rstest]
    // `/` is a real separator here (not encoded), and the prefix is preserved.
    #[case("https://api.atuin.sh", "https://api.atuin.sh/api/v0/me")]
    #[case("https://host.example/atuin", "https://host.example/atuin/api/v0/me")]
    #[case("https://host.example/atuin/", "https://host.example/atuin/api/v0/me")]
    fn append_path_cases(#[case] base: &str, #[case] expected: &str) {
        // `url_path!` requires a literal, so the path is fixed across cases.
        let url = parse(base).append_path(url_path!("api/v0/me")).unwrap();
        assert_eq!(url.as_str(), expected);
    }

    #[test]
    fn append_path_ignores_a_leading_slash() {
        let url = parse("https://h.example")
            .append_path(url_path!("/api/v0/me"))
            .unwrap();
        assert_eq!(url.as_str(), "https://h.example/api/v0/me");
    }

    // ---- Property-based invariants ------------------------------------------

    /// A guaranteed-valid `http`/`https` base URL, optionally with a port and a
    /// short path prefix.
    fn base_url() -> impl Strategy<Value = Url> {
        (
            prop::sample::select(vec!["http", "https"]),
            "[a-z][a-z0-9]{0,9}(\\.[a-z][a-z0-9]{0,9}){0,2}",
            prop::option::of(1u16..=65535),
            prop::collection::vec("[a-z0-9]{1,8}", 0..3),
        )
            .prop_map(|(scheme, host, port, prefix)| {
                let mut s = format!("{scheme}://{host}");
                if let Some(p) = port {
                    s.push_str(&format!(":{p}"));
                }
                for seg in prefix {
                    s.push('/');
                    s.push_str(&seg);
                }
                Url::parse(&s).expect("generated a valid base URL")
            })
    }

    /// A single path segment which may contain characters that must be encoded
    /// (spaces, `/`, `?`, `#`, …), but never a bare `.`/`..` (those are inert
    /// and pinned by their own `rstest` cases).
    fn segment() -> impl Strategy<Value = String> {
        "[a-zA-Z0-9 ._~!@/#?-]{1,12}"
            .prop_filter("dot segments are inert (tested separately)", |s| {
                s != "." && s != ".."
            })
    }

    /// The non-empty, still-encoded path segments of a URL.
    fn segments(url: &Url) -> Vec<String> {
        url.path_segments()
            .map(|s| s.filter(|x| !x.is_empty()).map(String::from).collect())
            .unwrap_or_default()
    }

    proptest! {
        /// `append` adds exactly one path segment — whatever the argument
        /// contains, including `/` (which is encoded, never a separator) — and
        /// never touches scheme/host/port or the existing prefix.
        #[test]
        fn append_adds_exactly_one_segment(base in base_url(), seg in segment()) {
            let joined = base.append(&seg).unwrap();

            prop_assert_eq!(joined.scheme(), base.scheme());
            prop_assert_eq!(joined.host_str(), base.host_str());
            prop_assert_eq!(joined.port(), base.port());

            let base_segs = segments(&base);
            let joined_segs = segments(&joined);
            prop_assert!(joined_segs.starts_with(&base_segs), "prefix not preserved");
            prop_assert_eq!(joined_segs.len(), base_segs.len() + 1);
        }

        /// The output is always fully encoded — no raw space survives.
        #[test]
        fn output_is_always_encoded(base in base_url(), seg in segment()) {
            let joined = base.append(&seg).unwrap();
            prop_assert!(!joined.as_str().contains(' '));
        }

        /// Chaining appends segments in order (simple segments round-trip
        /// verbatim, since they need no encoding).
        #[test]
        fn chaining_appends_in_order(base in base_url(), a in "[a-z0-9]{1,6}", b in "[a-z0-9]{1,6}") {
            let chained = base.append(&a).unwrap().append(&b).unwrap();
            let segs = segments(&chained);
            prop_assert_eq!(&segs[segs.len() - 2], &a);
            prop_assert_eq!(&segs[segs.len() - 1], &b);
        }
    }
}
