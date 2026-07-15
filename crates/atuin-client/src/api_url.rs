//! Shared helpers for building request URLs from a typed base [`Url`].

use eyre::{Result, eyre};
use reqwest::Url;

/// Append `path` onto `base`, preserving any path prefix already present on
/// `base` and percent-encoding each `/`-separated segment of `path`.
///
/// Unlike [`Url::join`], a leading `/` on `path` does not discard the base
/// path, and a `base` without a trailing slash does not drop its last
/// segment — so `https://host/prefix` + `api/v0/me` yields
/// `https://host/prefix/api/v0/me`.
pub fn join_path(base: &Url, path: &str) -> Result<Url> {
    let mut url = base.clone();
    {
        let mut segments = url
            .path_segments_mut()
            .map_err(|()| eyre!("URL cannot be a base: {base}"))?;
        // A trailing slash on the base is a trailing empty segment; drop it so
        // pushing new segments doesn't produce a `//`.
        segments.pop_if_empty();
        for segment in path.split('/').filter(|s| !s.is_empty()) {
            segments.push(segment);
        }
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn appends_path_to_host_only_base() {
        let url = join_path(&base("https://api.atuin.sh"), "api/v0/me").unwrap();
        assert_eq!(url.as_str(), "https://api.atuin.sh/api/v0/me");
    }

    #[test]
    fn leading_slash_on_path_is_ignored() {
        let url = join_path(&base("https://api.atuin.sh"), "/api/v0/me").unwrap();
        assert_eq!(url.as_str(), "https://api.atuin.sh/api/v0/me");
    }

    #[test]
    fn preserves_base_path_prefix_without_trailing_slash() {
        let url = join_path(&base("https://host.example/prefix"), "api/v0/me").unwrap();
        assert_eq!(url.as_str(), "https://host.example/prefix/api/v0/me");
    }

    #[test]
    fn preserves_base_path_prefix_with_trailing_slash() {
        let url = join_path(&base("https://host.example/prefix/"), "api/v0/me").unwrap();
        assert_eq!(url.as_str(), "https://host.example/prefix/api/v0/me");
    }

    #[test]
    fn percent_encodes_each_segment() {
        let url = join_path(&base("https://host.example"), "user/john doe").unwrap();
        assert_eq!(url.as_str(), "https://host.example/user/john%20doe");
    }
}
