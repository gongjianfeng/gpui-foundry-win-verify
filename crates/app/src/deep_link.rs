//! `app://` URL scheme parsing (standard/full).
//!
//! Supported routes:
//!
//! - `app://note/<id>` — select the note with numeric id `<id>`.
//! - `app://new?title=<text>&body=<text>` — create a note with the given
//!   title and body (`+` or `%20` decode to spaces, other `%XX` escapes are
//!   decoded as UTF-8; missing parameters default to empty strings).
//!
//! Anything else that starts with `app://` is [`DeepLink::Unknown`] so the
//! caller can show a status message instead of silently dropping it. Arguments
//! that are not `app://` URLs (flags, file paths, ...) are ignored.
//!
//! Percent-encoding is decoded leniently: malformed escapes are kept literally.
//! Registering `app://` with the operating system (Info.plist, `.desktop`
//! files) is out of scope; the app only inspects its own command-line
//! arguments and URLs forwarded by a second launch.

use app_core::domain::NoteId;

/// Prefix that identifies an application URL.
pub const SCHEME: &str = "app://";

/// A parsed `app://` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeepLink {
    /// `app://note/<id>` — select the note with this id.
    SelectNote(NoteId),
    /// `app://new?title=...&body=...` — create and select a note.
    NewNote {
        /// Initial title (percent-decoded).
        title: String,
        /// Initial body (percent-decoded).
        body: String,
    },
    /// An `app://` URL that does not match a supported route.
    Unknown(String),
}

/// Parses one argument into a [`DeepLink`], returning `None` for arguments
/// that do not start with `app://`.
#[must_use]
pub fn parse(input: &str) -> Option<DeepLink> {
    let rest = input.strip_prefix(SCHEME)?;
    let rest = rest.split('#').next().unwrap_or(rest);
    let (authority_and_path, query) = rest
        .split_once('?')
        .map_or((rest, None), |(before, after)| (before, Some(after)));
    let mut segments = authority_and_path.split('/');
    let host = segments.next().unwrap_or("");
    match host {
        "note" => {
            let path: Vec<&str> = segments.filter(|segment| !segment.is_empty()).collect();
            let selected = match path.as_slice() {
                [id] => id
                    .parse::<u64>()
                    .ok()
                    .map(|id| DeepLink::SelectNote(NoteId::new(id))),
                _ => None,
            };
            Some(selected.unwrap_or_else(|| DeepLink::Unknown(input.to_owned())))
        }
        "new" => {
            if segments.any(|segment| !segment.is_empty()) {
                return Some(DeepLink::Unknown(input.to_owned()));
            }
            let mut title = String::new();
            let mut body = String::new();
            if let Some(query) = query {
                for pair in query.split('&').filter(|pair| !pair.is_empty()) {
                    let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                    match key {
                        "title" => title = percent_decode(value),
                        "body" => body = percent_decode(value),
                        _ => {}
                    }
                }
            }
            Some(DeepLink::NewNote { title, body })
        }
        _ => Some(DeepLink::Unknown(input.to_owned())),
    }
}

/// Parses every `app://` URL in `args`, ignoring other arguments.
#[must_use]
pub fn from_args(args: &[String]) -> Vec<DeepLink> {
    args.iter().filter_map(|arg| parse(arg)).collect()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                if let (Some(high), Some(low)) =
                    (hex_digit(bytes[index + 1]), hex_digit(bytes[index + 2]))
                {
                    decoded.push((high << 4) | low);
                    index += 3;
                } else {
                    decoded.push(b'%');
                    index += 1;
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_note_selection_and_new_note_routes() {
        assert_eq!(
            parse("app://note/12"),
            Some(DeepLink::SelectNote(NoteId::new(12)))
        );
        assert_eq!(
            parse("app://note/0"),
            Some(DeepLink::SelectNote(NoteId::new(0)))
        );
        assert_eq!(
            parse("app://note/12/"),
            Some(DeepLink::SelectNote(NoteId::new(12)))
        );
        assert_eq!(
            parse("app://note/12#section"),
            Some(DeepLink::SelectNote(NoteId::new(12)))
        );
        assert_eq!(
            parse("app://new?title=Hello+World&body=line%201%0Aline%202"),
            Some(DeepLink::NewNote {
                title: "Hello World".to_owned(),
                body: "line 1\nline 2".to_owned(),
            })
        );
        assert_eq!(
            parse("app://new"),
            Some(DeepLink::NewNote {
                title: String::new(),
                body: String::new(),
            })
        );
        assert_eq!(
            parse("app://new?body=only&unknown=ignored"),
            Some(DeepLink::NewNote {
                title: String::new(),
                body: "only".to_owned(),
            })
        );
        assert_eq!(
            parse("app://new?title=%E4%B8%AD%E6%96%87"),
            Some(DeepLink::NewNote {
                title: "中文".to_owned(),
                body: String::new(),
            })
        );
    }

    #[test]
    fn unknown_routes_and_non_app_arguments() {
        assert_eq!(parse("http://example.com/note/1"), None);
        assert_eq!(parse("--flag"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("APP://note/1"), None);
        assert_eq!(
            parse("app://"),
            Some(DeepLink::Unknown("app://".to_owned()))
        );
        assert_eq!(
            parse("app://note/abc"),
            Some(DeepLink::Unknown("app://note/abc".to_owned()))
        );
        assert_eq!(
            parse("app://note/1/extra"),
            Some(DeepLink::Unknown("app://note/1/extra".to_owned()))
        );
        assert_eq!(
            parse("app://note"),
            Some(DeepLink::Unknown("app://note".to_owned()))
        );
        assert_eq!(
            parse("app://other?x=1"),
            Some(DeepLink::Unknown("app://other?x=1".to_owned()))
        );
    }

    #[test]
    fn percent_decoding_keeps_malformed_escapes_literal() {
        assert_eq!(
            parse("app://new?title=100%25&body=100%"),
            Some(DeepLink::NewNote {
                title: "100%".to_owned(),
                body: "100%".to_owned(),
            })
        );
        assert_eq!(
            parse("app://new?title=a%2"),
            Some(DeepLink::NewNote {
                title: "a%2".to_owned(),
                body: String::new(),
            })
        );
        assert_eq!(
            parse("app://new?title=a%ZZb"),
            Some(DeepLink::NewNote {
                title: "a%ZZb".to_owned(),
                body: String::new(),
            })
        );
        assert_eq!(
            parse("app://new?title=a%2Bb"),
            Some(DeepLink::NewNote {
                title: "a+b".to_owned(),
                body: String::new(),
            })
        );
    }

    #[test]
    fn from_args_filters_to_app_urls_only() {
        let args: Vec<String> = [
            "--open",
            "app://note/3",
            "notes.json",
            "app://new?title=Hi",
            "app://bogus",
        ]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
        assert_eq!(
            from_args(&args),
            vec![
                DeepLink::SelectNote(NoteId::new(3)),
                DeepLink::NewNote {
                    title: "Hi".to_owned(),
                    body: String::new(),
                },
                DeepLink::Unknown("app://bogus".to_owned()),
            ]
        );
        assert_eq!(from_args(&[]), Vec::new());
    }
}
