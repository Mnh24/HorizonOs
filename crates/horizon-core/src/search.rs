//! Extra Start menu search results, after the apps and settings: a
//! calculator ("12*7" shows "= 84"), files whose names match (recently
//! opened ones and those in the main personal folders), and "Search the
//! web". Each is an [`App`] whose command does the action, so the Start
//! menu shows and opens them like apps.

use std::fs;
use std::path::{Path, PathBuf};

use crate::apps::App;

/// Personal folders whose files (not subfolders) are searched by name.
const FOLDERS: [&str; 5] = ["Desktop", "Documents", "Downloads", "Pictures", "Music"];
const MAX_FILES: usize = 5;

/// The calculator result for `query`, when it is a sum.
pub fn calculation(query: &str) -> Option<App> {
    let value = calculate(query)?;
    let shown = format_number(value);
    Some(App {
        id: "search:calc".into(),
        name: format!("= {shown}"),
        summary: "Press Enter to copy the answer".into(),
        exec: format!("wl-copy {}", quote(&shown)),
        icon: "accessories-calculator".into(),
        keywords: Vec::new(),
    })
}

/// Files whose names contain `query`: recently opened first.
pub fn files(query: &str) -> Vec<App> {
    let query = query.trim().to_lowercase();
    if query.chars().count() < 3 {
        return Vec::new();
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = Vec::new();
    let recent = fs::read_to_string(home.join(".local/share/recently-used.xbel")).unwrap_or_default();
    for path in recent_files(&recent).into_iter().rev() {
        if matches(&path, &query) && path.exists() && !found.contains(&path) {
            found.push(path);
        }
    }
    for folder in FOLDERS {
        let Ok(entries) = fs::read_dir(home.join(folder)) else {
            continue;
        };
        for entry in entries.flatten().take(2000) {
            let path = entry.path();
            if matches(&path, &query) && !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found.truncate(MAX_FILES);
    found
        .into_iter()
        .map(|path| {
            let place = path
                .parent()
                .map(|p| p.strip_prefix(&home).unwrap_or(p).display().to_string())
                .unwrap_or_default();
            App {
                id: format!("search:file:{}", path.display()),
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                summary: if place.is_empty() { "Home".into() } else { place },
                exec: format!("xdg-open {}", quote(&path.to_string_lossy())),
                icon: if path.is_dir() { "folder" } else { "text-x-generic" }.into(),
                keywords: Vec::new(),
            }
        })
        .collect()
}

/// "Search the web for ..." in the default browser.
pub fn web(query: &str) -> Option<App> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    let encoded: String = query
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    Some(App {
        id: "search:web".into(),
        name: format!("Search the web for \u{201c}{query}\u{201d}"),
        summary: "Opens in the web browser".into(),
        exec: format!(
            "xdg-open {}",
            quote(&format!("https://duckduckgo.com/?q={encoded}"))
        ),
        icon: "web-browser".into(),
        keywords: Vec::new(),
    })
}

fn matches(path: &Path, query: &str) -> bool {
    path.file_name().is_some_and(|n| {
        !n.to_string_lossy().starts_with('.') && n.to_string_lossy().to_lowercase().contains(query)
    })
}

/// Quotes an argument for a desktop-file Exec line.
fn quote(arg: &str) -> String {
    format!(
        "\"{}\"",
        arg.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%")
    )
}

/// The local files in a `recently-used.xbel`, oldest first.
fn recent_files(xbel: &str) -> Vec<PathBuf> {
    xbel.split("href=\"file://")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(|href| PathBuf::from(percent_decode(&href.replace("&amp;", "&"))))
        .collect()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        let text = format!("{value:.10}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Evaluates `+ - * / % ^`, brackets and decimals (also `x`, `×`, `÷` and
/// `,` as a decimal point). `None` unless the text is a sum with at least
/// one operator, so a plain number or a word is not a calculation.
pub fn calculate(text: &str) -> Option<f64> {
    let text = text.trim().strip_prefix('=').unwrap_or(text.trim());
    let tokens = tokenize(text)?;
    if !tokens.iter().any(|t| matches!(t, Token::Op(_))) {
        return None;
    }
    let mut parser = Parser { tokens, at: 0 };
    let value = parser.sum()?;
    (parser.at == parser.tokens.len() && value.is_finite()).then_some(value)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Number(f64),
    Op(char),
    Open,
    Close,
}

fn tokenize(text: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            ' ' => {
                chars.next();
            }
            '0'..='9' | '.' | ',' => {
                let mut number = String::new();
                while let Some(&d) = chars.peek() {
                    if d.is_ascii_digit() || d == '.' || d == ',' {
                        number.push(if d == ',' { '.' } else { d });
                        chars.next();
                    } else {
                        break;
                    }
                }
                tokens.push(Token::Number(number.parse().ok()?));
            }
            '+' | '-' | '*' | '/' | '%' | '^' => {
                tokens.push(Token::Op(c));
                chars.next();
            }
            'x' | 'X' | '\u{00d7}' => {
                tokens.push(Token::Op('*'));
                chars.next();
            }
            '\u{00f7}' => {
                tokens.push(Token::Op('/'));
                chars.next();
            }
            '(' => {
                tokens.push(Token::Open);
                chars.next();
            }
            ')' => {
                tokens.push(Token::Close);
                chars.next();
            }
            _ => return None,
        }
    }
    Some(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.at).copied()
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        while let Some(Token::Op(op @ ('+' | '-'))) = self.peek() {
            self.at += 1;
            let right = self.product()?;
            value = if op == '+' { value + right } else { value - right };
        }
        Some(value)
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.power()?;
        while let Some(Token::Op(op @ ('*' | '/' | '%'))) = self.peek() {
            self.at += 1;
            let right = self.power()?;
            value = match op {
                '*' => value * right,
                '/' => value / right,
                _ => value % right,
            };
        }
        Some(value)
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.peek() == Some(Token::Op('^')) {
            self.at += 1;
            let exponent = self.power()?;
            return Some(base.powf(exponent));
        }
        Some(base)
    }

    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            Token::Op('-') => {
                self.at += 1;
                Some(-self.unary()?)
            }
            Token::Op('+') => {
                self.at += 1;
                self.unary()
            }
            Token::Number(n) => {
                self.at += 1;
                Some(n)
            }
            Token::Open => {
                self.at += 1;
                let value = self.sum()?;
                (self.peek() == Some(Token::Close)).then(|| {
                    self.at += 1;
                    value
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates() {
        assert_eq!(calculate("12*7"), Some(84.0));
        assert_eq!(calculate("2 + 3 * 4"), Some(14.0));
        assert_eq!(calculate("(2+3)x4"), Some(20.0));
        assert_eq!(calculate("2^3^2"), Some(512.0));
        assert_eq!(calculate("-5 + 2"), Some(-3.0));
        assert_eq!(calculate("7 ÷ 2"), Some(3.5));
        assert_eq!(calculate("1,5*2"), Some(3.0));
        assert_eq!(calculate("42"), None);
        assert_eq!(calculate("firefox"), None);
        assert_eq!(calculate("1/0"), None);
        assert_eq!(calculate("(1+2"), None);
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(format_number(84.0), "84");
    }

    #[test]
    fn reads_recent_files() {
        let xbel = r#"<bookmark href="file:///home/ali/Documents/My%20CV.pdf" added="x"/>
<bookmark href="https://example.com" />
<bookmark href="file:///home/ali/a&amp;b.txt"/>"#;
        assert_eq!(
            recent_files(xbel),
            vec![
                PathBuf::from("/home/ali/Documents/My CV.pdf"),
                PathBuf::from("/home/ali/a&b.txt")
            ]
        );
    }

    #[test]
    fn web_search_and_quoting() {
        let app = web("50% off \"shoes\"").unwrap();
        let command = app.command();
        assert_eq!(command[0], "xdg-open");
        assert_eq!(command[1], "https://duckduckgo.com/?q=50%25+off+%22shoes%22");
        let calc = calculation("6*7").unwrap();
        assert_eq!(calc.command(), vec!["wl-copy", "42"]);
    }
}
