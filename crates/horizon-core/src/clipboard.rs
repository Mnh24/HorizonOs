//! Clipboard history (kept by cliphist, which the session starts) and the
//! emoji list for the Clipboard & Emoji window (Win+V, Win+.).

use std::io::Write;
use std::process::{Command, Stdio};

/// One copied thing in the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    /// cliphist's line for it ("id<TAB>preview"); used to get it back.
    pub line: String,
    pub preview: String,
    /// A picture rather than text.
    pub picture: bool,
}

/// What was copied, newest first.
pub fn history() -> Vec<Clip> {
    Command::new("cliphist")
        .arg("list")
        .output()
        .map(|o| parse_history(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

fn parse_history(text: &str) -> Vec<Clip> {
    text.lines()
        .filter_map(|line| {
            let (_, preview) = line.split_once('\t')?;
            let picture = preview.starts_with("[[ binary data");
            let preview = if picture {
                "Picture".to_string()
            } else {
                preview.trim().to_string()
            };
            Some(Clip {
                line: line.to_string(),
                preview,
                picture,
            })
        })
        .collect()
}

fn run_with_input(program: &str, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program} is not installed ({e})"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input).map_err(|e| e.to_string())?;
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!("{program} did not work"))
    }
}

/// Puts `bytes` on the clipboard, ready for Ctrl+V. wl-copy stays in the
/// background to hand them over, so this returns at once.
pub fn copy(bytes: &[u8]) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("wl-copy is not installed ({e})"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(bytes).map_err(|e| e.to_string())?;
    }
    child.wait().map_err(|e| e.to_string())?;
    Ok(())
}

/// Copies an old clip again, so it is what Ctrl+V pastes.
pub fn copy_clip(clip: &Clip) -> Result<(), String> {
    let bytes = run_with_input("cliphist", &["decode"], clip.line.as_bytes())?;
    copy(&bytes)
}

pub fn delete_clip(clip: &Clip) -> Result<(), String> {
    run_with_input("cliphist", &["delete"], clip.line.as_bytes()).map(drop)
}

pub fn clear_history() -> Result<(), String> {
    run_with_input("cliphist", &["wipe"], b"").map(drop)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emoji {
    pub text: String,
    pub name: String,
    pub group: usize,
}

/// The emoji groups, as Unicode names them, with our short names.
pub const GROUPS: &[(&str, &str)] = &[
    ("Smileys & Emotion", "Smileys"),
    ("People & Body", "People"),
    ("Animals & Nature", "Nature"),
    ("Food & Drink", "Food"),
    ("Travel & Places", "Travel"),
    ("Activities", "Activities"),
    ("Objects", "Objects"),
    ("Symbols", "Symbols"),
    ("Flags", "Flags"),
];

/// The list of every emoji, from the unicode-emoji package.
const EMOJI_TEST: &str = "/usr/share/unicode/emoji/emoji-test.txt";

/// A few to offer when the full list is missing.
const FALLBACK: &str = "😀 grinning face;😂 face with tears of joy;🥰 smiling face with hearts;😍 smiling face with heart-eyes;😊 smiling face with smiling eyes;😉 winking face;😎 smiling face with sunglasses;🤔 thinking face;😢 crying face;😭 loudly crying face;😡 enraged face;😴 sleeping face;🥳 partying face;😇 smiling face with halo;🙄 face with rolling eyes;😅 grinning face with sweat;❤️ red heart;💔 broken heart;👍 thumbs up;👎 thumbs down;👏 clapping hands;🙏 folded hands;👋 waving hand;💪 flexed biceps;🔥 fire;✨ sparkles;🎉 party popper;⭐ star;✅ check mark button;❌ cross mark";

/// Every emoji, without the skin-tone versions, grouped.
pub fn emojis() -> Vec<Emoji> {
    match std::fs::read_to_string(EMOJI_TEST) {
        Ok(text) => parse_emoji_test(&text),
        Err(_) => FALLBACK
            .split(';')
            .filter_map(|entry| {
                let (text, name) = entry.split_once(' ')?;
                Some(Emoji {
                    text: text.to_string(),
                    name: name.to_string(),
                    group: 0,
                })
            })
            .collect(),
    }
}

fn parse_emoji_test(text: &str) -> Vec<Emoji> {
    let mut group = None;
    let mut found = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("# group: ") {
            group = GROUPS.iter().position(|(full, _)| *full == name.trim());
            continue;
        }
        let Some(group) = group else { continue };
        if line.starts_with('#') || !line.contains("; fully-qualified") {
            continue;
        }
        // "1F600 ; fully-qualified # 😀 E1.0 grinning face"
        let Some((_, comment)) = line.split_once('#') else {
            continue;
        };
        let mut words = comment.trim().splitn(3, ' ');
        let (Some(emoji), Some(_version), Some(name)) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        if name.contains("skin tone") {
            continue;
        }
        found.push(Emoji {
            text: emoji.to_string(),
            name: name.to_string(),
            group,
        });
    }
    found
}

/// Emoji whose name has every word of `query`.
pub fn search_emoji<'a>(all: &'a [Emoji], query: &str) -> Vec<&'a Emoji> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    all.iter()
        .filter(|e| words.iter().all(|w| e.name.contains(w.as_str())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_history() {
        let clips = parse_history("12\thello world\n11\t[[ binary data 20 KiB png 64x64 ]]\n");
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[0].preview, "hello world");
        assert!(clips[1].picture);
        assert_eq!(clips[1].line, "11\t[[ binary data 20 KiB png 64x64 ]]");
    }

    #[test]
    fn reads_the_emoji_list() {
        let text = "# group: Smileys & Emotion\n\
            1F600 ; fully-qualified # 😀 E1.0 grinning face\n\
            263A ; unqualified # ☺ E0.6 smiling face\n\
            # group: People & Body\n\
            1F44B ; fully-qualified # 👋 E0.6 waving hand\n\
            1F44B 1F3FB ; fully-qualified # 👋🏻 E1.0 waving hand: light skin tone\n\
            # group: Component\n\
            1F3FB ; component # 🏻 E1.0 light skin tone\n";
        let all = parse_emoji_test(text);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].text, "😀");
        assert_eq!(all[1].group, 1);
        assert_eq!(search_emoji(&all, "Wav")[0].name, "waving hand");
        assert!(emojis().len() >= 30);
    }
}
