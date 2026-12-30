//! Where a repository was cloned from, as far as it takes to see that two are the same.

use std::path::Path;

use gix::bstr::{BStr, ByteSlice};
use gix::url::{Scheme, Url};
use sorcerer_leyline_platform::files::os_str_of;

use crate::domain::ids::Fields;

/// The mark of a remote's address, 64 hex characters: the BLAKE3 of what is compared. Nothing
/// else is kept, as an address can hold a password or a token. `None` for one that is not
/// surely the same place for every clone: a relative path, or a helper's.
///
/// These are one address, without the user, the password, what follows a `?`, the usual port
/// and the `.git`: `https://ann:secret@example.com/shop/till.git`,
/// `ssh://git@example.com:22/shop/till` and `git@example.com:shop/till.git`.
///
/// `ann@example.com:till` is another, and keeps its user: on a server that is no host of
/// repositories it is a folder of Ann's own.
pub(super) fn mark_of(address: &BStr) -> Option<String> {
    let url = gix::url::parse(address).ok()?;
    let fields = match &url.scheme {
        Scheme::File => of_a_folder(&url)?,
        Scheme::Ssh if url.user() != Some("git") => of_a_user(&url)?,
        Scheme::Ssh => of_a_host(&url, SSH_PORT)?,
        Scheme::Https => of_a_host(&url, 443)?,
        Scheme::Http => of_a_host(&url, 80)?,
        Scheme::Git => of_a_host(&url, 9418)?,
        _ => return None,
    };
    Some(blake3::Hash::from_bytes(fields.id()).to_hex().to_string())
}

const SSH_PORT: u16 = 22;

fn of_a_folder(url: &Url) -> Option<Fields> {
    let is_absolute = Path::new(os_str_of(&url.path)?).is_absolute();
    is_absolute.then(|| with_bytes(Fields::of("folder address"), without_last_slash(&url.path)))
}

/// The path keeps its first slash: with it, it is from the server's root, and without it from
/// the user's own folder.
fn of_a_user(url: &Url) -> Option<Fields> {
    let user = Fields::of("ssh address").string(url.user().unwrap_or_default());
    let host = user.string(&host_of(url, SSH_PORT)?);
    Some(with_bytes(host, without_last_slash(&url.path)))
}

fn of_a_host(url: &Url, usual_port: u16) -> Option<Fields> {
    let path = url.path_query_fragment().path.trim_with(|c| c == '/');
    let path = path.strip_suffix(b".git").unwrap_or(path);
    if path.is_empty() {
        return None;
    }
    let host = Fields::of("address").string(&host_of(url, usual_port)?);
    Some(with_bytes(host, path))
}

/// `example.com`, or `example.com:8443` where the port is not the usual one.
fn host_of(url: &Url, usual_port: u16) -> Option<String> {
    let host = url.host().filter(|host| !host.is_empty())?;
    let host = host.to_ascii_lowercase();
    Some(match url.port {
        Some(port) if port != usual_port => format!("{host}:{port}"),
        _ => host,
    })
}

fn without_last_slash(path: &[u8]) -> &[u8] {
    path.trim_end_with(|c| c == '/')
}

fn with_bytes(fields: Fields, bytes: &[u8]) -> Fields {
    fields.number(bytes.len()).fixed(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(address: &str) -> Option<String> {
        mark_of(address.into())
    }

    #[test]
    fn one_place_has_one_mark_however_it_is_written() {
        let till = mark("https://example.com/shop/till").unwrap();
        for same in [
            "https://example.com/shop/till.git",
            "https://example.com/shop/till/",
            "https://EXAMPLE.com:443/shop/till.git",
            "https://ann@example.com/shop/till",
            "https://ann:secret@example.com/shop/till.git",
            "https://example.com/shop/till.git?access_token=secret",
            "https://example.com/shop/till#secret",
            "http://example.com/shop/till",
            "git://example.com/shop/till.git",
            "git@example.com:shop/till.git",
            "git@example.com:/shop/till.git",
            "ssh://git@example.com/shop/till.git",
            "ssh://git@example.com:22/shop/till.git",
        ] {
            assert_eq!(mark(same).as_ref(), Some(&till), "{same}");
        }
    }

    #[test]
    fn what_may_be_another_place_has_another_mark() {
        let all = [
            "https://example.com/shop/till",
            "https://example.com/ann/till",
            "https://example.com/shop/Till",
            "https://example.com:8443/shop/till",
            "https://example.org/shop/till",
            "example.com:shop/till",
            "ann@example.com:shop/till",
            "bob@example.com:shop/till",
            "ann@example.com:/shop/till",
        ];
        let marks: std::collections::BTreeSet<String> =
            all.iter().map(|a| mark(a).expect(a)).collect();
        assert_eq!(marks.len(), all.len());
    }

    #[test]
    fn what_is_no_one_place_has_no_mark() {
        for none in [
            "",
            "../till",
            "till",
            "https://example.com",
            "https://example.com/",
            "ext::sh -c secret",
            "s3://key:secret@bucket/till",
        ] {
            assert_eq!(mark(none), None, "{none}");
        }
    }

    #[test]
    fn a_folder_is_an_address_too() {
        let dir = std::env::temp_dir();
        let dir = dir.to_str().unwrap().trim_end_matches(['/', '\\']);
        let (till, shop) = (format!("{dir}/till"), format!("{dir}/shop"));
        assert!(mark(&till).is_some());
        assert_eq!(mark(&till), mark(&format!("{till}/")));
        assert_ne!(mark(&till), mark(&shop));
    }

    /// The marks are kept, so what they are made of never changes.
    #[test]
    fn the_mark_of_one_address_is_written_out() {
        let made_of =
            b"leyline address\0\x01\x0b\0\0\0\0\0\0\0example.com\x09\0\0\0\0\0\0\0shop/till";
        assert_eq!(
            mark("https://example.com/shop/till.git"),
            Some(blake3::hash(made_of).to_hex().to_string())
        );
    }
}
