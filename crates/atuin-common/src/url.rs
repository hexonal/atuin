//! General-purpose URL utilities.

use ::url::Url;
use thiserror::Error;

/// The URL is a "cannot-be-a-base" URL (e.g. `mailto:` or `data:`) with no
/// hierarchical path, so [`UrlJoinPathExt::join_path`] has nothing to append to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("URL cannot be a base: it has no hierarchical path to append segments to")]
pub struct NonSplittableUrlError;

/// Extension methods for [`Url`].
pub trait UrlJoinPathExt {
    /// Append `path` onto this URL as one or more path segments, preserving any
    /// path prefix already present and percent-encoding each `/`-separated
    /// segment.
    ///
    /// Unlike [`Url::join`] — which implements RFC 3986 relative-reference
    /// resolution — this never treats the base's last path segment as a "file"
    /// to be replaced. `Url::join` drops the base's final segment when the base
    /// has no trailing slash, and discards the base path entirely when `path`
    /// begins with `/`. This method always *appends*, so it round-trips a base
    /// that is itself hosted under a path prefix:
    ///
    /// ```
    /// use atuin_common::url::UrlJoinPathExt;
    ///
    /// let base = url::Url::parse("https://host.example/atuin").unwrap();
    /// assert_eq!(
    ///     base.join_path("api/v0/me").unwrap().as_str(),
    ///     "https://host.example/atuin/api/v0/me",
    /// );
    ///
    /// // `Url::join` would instead drop the `/atuin` prefix:
    /// assert_eq!(
    ///     base.join("api/v0/me").unwrap().as_str(),
    ///     "https://host.example/api/v0/me",
    /// );
    /// ```
    ///
    /// That prefix case is a supported deployment: the Atuin sync/hub server can
    /// be mounted under a URL path prefix (its `path` setting nests every
    /// route), with clients pointing at e.g. `https://host.example/atuin`.
    ///
    /// A leading `/` on `path` is ignored, and empty segments (from a leading,
    /// trailing, or doubled `/`) are dropped, so a `//` is never produced.
    ///
    /// # Errors
    ///
    /// Returns [`NonSplittableUrlError`] only if the URL "cannot be a base" —
    /// e.g. `mailto:` or `data:` URLs, which have no hierarchical path to append
    /// to. This mirrors the failure condition of [`Url::path_segments_mut`]; for
    /// any `http` or `https` URL it always succeeds.
    fn join_path(&self, path: impl AsRef<str>) -> Result<Url, NonSplittableUrlError>;
}

impl UrlJoinPathExt for Url {
    fn join_path(&self, path: impl AsRef<str>) -> Result<Url, NonSplittableUrlError> {
        let mut url = self.clone();
        {
            // `path_segments_mut` is the only fallible step, and it fails
            // exactly when the URL cannot be a base.
            let mut segments = url
                .path_segments_mut()
                .map_err(|()| NonSplittableUrlError)?;

            // A trailing slash on the base shows up as a trailing empty
            // segment; drop it so pushing new segments can't produce a `//`.
            segments.pop_if_empty();

            // Push each non-empty segment individually: `push` percent-encodes
            // the segment, and skipping empties collapses leading/trailing/
            // doubled slashes in `path`.
            for segment in path.as_ref().split('/').filter(|s| !s.is_empty()) {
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
    // Host-only base: the common case. Base's normalized path is "/", so the
    // segments simply append.
    #[case("https://api.atuin.sh", "api/v0/me", "https://api.atuin.sh/api/v0/me")]
    #[case("https://api.atuin.sh/", "api/v0/me", "https://api.atuin.sh/api/v0/me")]
    // Path-prefixed base (the reason this method exists): prefix is preserved
    // whether or not the base has a trailing slash.
    #[case(
        "https://host.example/atuin",
        "api/v0/me",
        "https://host.example/atuin/api/v0/me"
    )]
    #[case(
        "https://host.example/atuin/",
        "api/v0/me",
        "https://host.example/atuin/api/v0/me"
    )]
    #[case(
        "https://host.example/deep/prefix",
        "a/b/c",
        "https://host.example/deep/prefix/a/b/c"
    )]
    // A leading slash on `path` is ignored (does NOT reset to the root).
    #[case("https://host.example/atuin", "/api/v0/me", "https://host.example/atuin/api/v0/me")]
    // Empty / doubled slashes collapse; no `//` is produced.
    #[case("https://h.example", "a//b", "https://h.example/a/b")]
    #[case("https://h.example", "//a/b/", "https://h.example/a/b")]
    // Each segment is percent-encoded.
    #[case("https://h.example", "user/john doe", "https://h.example/user/john%20doe")]
    #[case("https://h.example", "a?b/c#d", "https://h.example/a%3Fb/c%23d")]
    // A port is preserved.
    #[case("https://h.example:8443/x", "y", "https://h.example:8443/x/y")]
    // `.` and `..` segments are inert — they add nothing and, crucially, can
    // never escape the base prefix. There is no path traversal: a `..`-laden
    // path stays firmly under the base.
    #[case("https://host.example/atuin", "./x", "https://host.example/atuin/x")]
    #[case(
        "https://host.example/atuin",
        "../../etc/passwd",
        "https://host.example/atuin/etc/passwd"
    )]
    fn join_path_cases(#[case] base: &str, #[case] path: &str, #[case] expected: &str) {
        assert_eq!(parse(base).join_path(path).unwrap().as_str(), expected);
    }

    #[rstest]
    #[case("mailto:someone@example.com")]
    #[case("data:text/plain,hello")]
    #[case("tel:+123456789")]
    fn cannot_be_a_base_is_err(#[case] base: &str) {
        assert_eq!(parse(base).join_path("anything"), Err(NonSplittableUrlError));
    }

    #[test]
    fn empty_path_is_a_noop_on_the_segments() {
        // Appending nothing leaves the (normalized) path unchanged.
        assert_eq!(
            parse("https://h.example/atuin").join_path("").unwrap().as_str(),
            "https://h.example/atuin"
        );
    }

    #[test]
    fn accepts_str_and_string() {
        let base = parse("https://h.example");
        let owned = String::from("api/v0/me");
        // Exercises the `impl AsRef<str>` bound for both &str and String.
        assert_eq!(base.join_path("api/v0/me").unwrap(), base.join_path(&owned).unwrap());
        assert_eq!(base.join_path(owned).unwrap().as_str(), "https://h.example/api/v0/me");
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

    /// A relative path of 0..4 segments. Segments may contain spaces and other
    /// characters that must be percent-encoded, but never `/` (the separator we
    /// test separately) and never a bare `.`/`..` (dot segments are inert — the
    /// count invariant below assumes each segment appends exactly one, and dot
    /// segments are pinned by their own `rstest` cases instead).
    fn rel_path() -> impl Strategy<Value = String> {
        let segment = "[a-zA-Z0-9 ._~!@-]{1,8}"
            .prop_filter("dot segments are inert (tested separately)", |s| {
                s != "." && s != ".."
            });
        prop::collection::vec(segment, 0..4).prop_map(|segs| segs.join("/"))
    }

    /// The non-empty, still-encoded path segments of a URL.
    fn segments(url: &Url) -> Vec<String> {
        url.path_segments()
            .map(|s| s.filter(|x| !x.is_empty()).map(String::from).collect())
            .unwrap_or_default()
    }

    proptest! {
        /// Scheme, host and port are never altered, and the base's path is
        /// always preserved as a prefix of the result — with exactly the
        /// path's non-empty segments appended.
        #[test]
        fn preserves_origin_and_appends_prefix(base in base_url(), path in rel_path()) {
            let joined = base.join_path(&path).unwrap();

            prop_assert_eq!(joined.scheme(), base.scheme());
            prop_assert_eq!(joined.host_str(), base.host_str());
            prop_assert_eq!(joined.port(), base.port());

            let base_segs = segments(&base);
            let joined_segs = segments(&joined);
            let appended = path.split('/').filter(|s| !s.is_empty()).count();

            prop_assert!(joined_segs.starts_with(&base_segs), "prefix not preserved");
            prop_assert_eq!(joined_segs.len(), base_segs.len() + appended);
        }

        /// A leading `/` on the path can never change the result.
        #[test]
        fn leading_slash_is_irrelevant(base in base_url(), path in rel_path()) {
            let without = base.join_path(&path).unwrap();
            let with = base.join_path(format!("/{path}")).unwrap();
            prop_assert_eq!(without, with);
        }

        /// The output never contains a raw space — every segment is encoded.
        #[test]
        fn output_is_always_encoded(base in base_url(), path in rel_path()) {
            let joined = base.join_path(&path).unwrap();
            prop_assert!(!joined.as_str().contains(' '));
        }

        /// Joining `a/b` in one call equals joining `a` then `b` in two.
        #[test]
        fn joining_is_associative(base in base_url(), a in "[a-z0-9]{1,8}", b in "[a-z0-9]{1,8}") {
            let one = base.join_path(format!("{a}/{b}")).unwrap();
            let two = base.join_path(&a).unwrap().join_path(&b).unwrap();
            prop_assert_eq!(one, two);
        }
    }
}
