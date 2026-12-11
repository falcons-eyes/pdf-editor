//! The template syntax of the string tables.
//!
//! ```text
//! plain text            copied as is
//! {name}                an argument; a placeholder with no matching argument stays as written ({이름} in a
//!                       text-stamp hint is meant to be shown literally)
//! {fm} {pc}             file manager / computer word for the platform (Finder, 파일 탐색기, 파일 앱 / Mac, PC, 기기)
//! {을} {이} {은} {과} {으로}
//!                       Korean particle chosen for the value inserted just before it (을/를, 이/가, 은/는, 과/와, 으로/로)
//! {n, plural, =0 {..} =1 {..} one {..} other {..}}
//!                       exact matches first, then the language's category (English: one for 1, other otherwise;
//!                       Korean: always other), then other. A missing or non-numeric argument counts as 0.
//! {v, select, a {..} b {..} other {..}}
//!                       chosen by the argument's text, else other
//! **bold**              left in the text; see `rich()`
//! ```
//! Shortcut glyphs (⌘ ⇧ ⌥ ⌫) in a template read as Ctrl / Shift / Alt / Delete on Windows; this is applied to the
//! template before arguments go in, so user data is never rewritten.

use crate::{Arg, Lang, Platform};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node<'a> {
    Text(&'a str),
    Arg(&'a str),
    Plural { var: &'a str, arms: Vec<(Sel<'a>, Vec<Node<'a>>)> },
    Select { var: &'a str, arms: Vec<(&'a str, Vec<Node<'a>>)> },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Sel<'a> {
    Exact(i64),
    Cat(&'a str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub pos: usize,
    pub msg: &'static str,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at byte {}", self.msg, self.pos)
    }
}

struct Parser<'a> {
    s: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<char> {
        self.s[self.pos..].chars().next()
    }
    fn err<T>(&self, msg: &'static str) -> Result<T, ParseError> {
        Err(ParseError { pos: self.pos, msg })
    }
    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }
    fn word(&mut self) -> &'a str {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c == ',' || c == '{' || c == '}' || c == ' ' {
                break;
            }
            self.pos += c.len_utf8();
        }
        &self.s[start..self.pos]
    }
    fn expect(&mut self, c: char) -> Result<(), ParseError> {
        if self.peek() == Some(c) {
            self.pos += 1;
            Ok(())
        } else {
            match c {
                '{' => self.err("expected '{'"),
                '}' => self.err("expected '}'"),
                _ => self.err("expected ','"),
            }
        }
    }

    /// Nodes until a closing brace (not consumed) or the end.
    fn nodes(&mut self, nested: bool) -> Result<Vec<Node<'a>>, ParseError> {
        let mut out = Vec::new();
        let mut text_start = self.pos;
        while let Some(c) = self.peek() {
            match c {
                '{' => {
                    if text_start < self.pos {
                        out.push(Node::Text(&self.s[text_start..self.pos]));
                    }
                    out.push(self.placeholder()?);
                    text_start = self.pos;
                }
                '}' => {
                    if !nested {
                        return self.err("unmatched '}'");
                    }
                    break;
                }
                _ => self.pos += c.len_utf8(),
            }
        }
        if text_start < self.pos {
            out.push(Node::Text(&self.s[text_start..self.pos]));
        }
        Ok(out)
    }

    fn placeholder(&mut self) -> Result<Node<'a>, ParseError> {
        self.expect('{')?;
        let name_start = self.pos;
        let name = self.word();
        if name.is_empty() {
            return self.err("empty placeholder");
        }
        match self.peek() {
            Some('}') => {
                self.pos += 1;
                Ok(Node::Arg(name))
            }
            Some(',') => {
                self.pos += 1;
                self.skip_ws();
                let kind = self.word();
                self.skip_ws();
                self.expect(',')?;
                match kind {
                    "plural" => {
                        let mut arms = Vec::new();
                        loop {
                            self.skip_ws();
                            if self.peek() == Some('}') {
                                self.pos += 1;
                                break;
                            }
                            let sel = self.word();
                            let sel = if let Some(num) = sel.strip_prefix('=') {
                                match num.parse() {
                                    Ok(n) => Sel::Exact(n),
                                    Err(_) => return self.err("bad exact plural selector"),
                                }
                            } else if matches!(sel, "zero" | "one" | "two" | "few" | "many" | "other") {
                                Sel::Cat(sel)
                            } else {
                                return self.err("unknown plural selector");
                            };
                            self.skip_ws();
                            self.expect('{')?;
                            let body = self.nodes(true)?;
                            self.expect('}')?;
                            arms.push((sel, body));
                        }
                        if !arms.iter().any(|(s, _)| *s == Sel::Cat("other")) {
                            return Err(ParseError { pos: name_start, msg: "plural without 'other'" });
                        }
                        Ok(Node::Plural { var: name, arms })
                    }
                    "select" => {
                        let mut arms = Vec::new();
                        loop {
                            self.skip_ws();
                            if self.peek() == Some('}') {
                                self.pos += 1;
                                break;
                            }
                            let sel = self.word();
                            if sel.is_empty() {
                                return self.err("empty select key");
                            }
                            self.skip_ws();
                            self.expect('{')?;
                            let body = self.nodes(true)?;
                            self.expect('}')?;
                            arms.push((sel, body));
                        }
                        if !arms.iter().any(|(s, _)| *s == "other") {
                            return Err(ParseError { pos: name_start, msg: "select without 'other'" });
                        }
                        Ok(Node::Select { var: name, arms })
                    }
                    _ => self.err("unknown block kind (plural or select)"),
                }
            }
            _ => self.err("placeholder not closed"),
        }
    }
}

pub(crate) fn parse(s: &str) -> Result<Vec<Node<'_>>, ParseError> {
    let mut p = Parser { s, pos: 0 };
    let nodes = p.nodes(false)?;
    if p.pos != s.len() {
        return p.err("trailing text");
    }
    Ok(nodes)
}

/// Every argument name a template reads (simple placeholders and plural/select variables), reserved words included.
pub(crate) fn names<'a>(nodes: &[Node<'a>], out: &mut Vec<&'a str>) {
    for n in nodes {
        match n {
            Node::Text(_) => {}
            Node::Arg(a) => out.push(a),
            Node::Plural { var, arms } => {
                out.push(var);
                for (_, b) in arms {
                    names(b, out);
                }
            }
            Node::Select { var, arms } => {
                out.push(var);
                for (_, b) in arms {
                    names(b, out);
                }
            }
        }
    }
}

const KEYS_WIN: [(&str, &str); 6] = [
    ("⇧⌘", "Ctrl+Shift+"),
    ("⌥⌘", "Ctrl+Alt+"),
    ("⌘", "Ctrl+"),
    ("⇧ ", "Shift + "),
    ("⌥ ", "Alt + "),
    ("⌫", "Delete"),
];

/// Shortcut glyphs as the platform names them (only Windows changes them).
pub fn kbd(platform: Platform, s: &str) -> String {
    if platform != Platform::Windows {
        return s.to_string();
    }
    KEYS_WIN.iter().fold(s.to_string(), |v, (from, to)| v.replace(from, to))
}

pub(crate) const PARTICLES: [(&str, &str, &str); 5] =
    [("을", "을", "를"), ("이", "이", "가"), ("은", "은", "는"), ("과", "과", "와"), ("으로", "으로", "로")];

/// 0 open syllable, 1 closed, 2 closed with ㄹ (takes 로 like an open one). Same rules as the web app.
pub fn final_sound(word: &str) -> u8 {
    let Some(c) = word.trim().chars().last() else { return 0 };
    let code = c as u32;
    if (0xac00..=0xd7a3).contains(&code) {
        let f = (code - 0xac00) % 28;
        return if f == 0 { 0 } else if f == 8 { 2 } else { 1 };
    }
    if let Some(d) = c.to_digit(10) {
        return [1, 2, 0, 1, 0, 0, 1, 2, 2, 0][d as usize]; // 영 일 이 삼 사 오 육 칠 팔 구
    }
    match c.to_ascii_lowercase() {
        'l' | 'r' => 2, // 엘 알
        'm' | 'n' => 1, // 엠 엔
        _ => 0,
    }
}

pub(crate) struct Ctx<'r> {
    pub lang: Lang,
    pub platform: Platform,
    pub args: &'r [(&'r str, Arg)],
    pub last: String,
    /// looks up the OS words ({fm}, {pc}) in the same table
    pub word: &'r dyn Fn(&str) -> String,
}

impl Ctx<'_> {
    fn arg(&self, name: &str) -> Option<&Arg> {
        self.args.iter().find(|(k, _)| *k == name).map(|(_, v)| v)
    }
    fn num(&self, name: &str) -> i64 {
        match self.arg(name) {
            Some(Arg::Num(n)) => *n,
            Some(Arg::Text(s)) => s.trim().parse().unwrap_or(0),
            None => 0,
        }
    }
    fn category(&self, n: i64) -> &'static str {
        match self.lang {
            Lang::En if n == 1 => "one",
            _ => "other",
        }
    }
}

pub(crate) fn render(nodes: &[Node<'_>], cx: &mut Ctx<'_>, out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Arg(name) => {
                let name = *name;
                if name == "fm" {
                    cx.last = match cx.platform {
                        Platform::Android | Platform::Ios => (cx.word)("os.fmAndroid"),
                        Platform::Windows => (cx.word)("os.fmWin"),
                        Platform::Mac => "Finder".into(),
                    };
                    out.push_str(&cx.last);
                } else if name == "pc" {
                    cx.last = match cx.platform {
                        Platform::Android | Platform::Ios => (cx.word)("os.device"),
                        Platform::Windows => "PC".into(),
                        Platform::Mac => "Mac".into(),
                    };
                    out.push_str(&cx.last);
                } else if name == "app" {
                    // the app's own name: an `app` argument ("Sealworks Native" for the GitHub DMG's native Mac app), else Sealworks
                    cx.last = cx.arg("app").map(|v| v.to_string()).unwrap_or_else(|| "Sealworks".into());
                    out.push_str(&cx.last);
                } else if let Some((k, a, b)) = PARTICLES.iter().find(|(k, _, _)| *k == name) {
                    let f = final_sound(&cx.last);
                    let pick = if *k == "으로" { f == 1 } else { f != 0 };
                    out.push_str(if pick { a } else { b });
                } else if let Some(v) = cx.arg(name) {
                    cx.last = v.to_string();
                    out.push_str(&cx.last);
                } else {
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            }
            Node::Plural { var, arms } => {
                let n = cx.num(var);
                let cat = cx.category(n);
                let body = arms
                    .iter()
                    .find(|(s, _)| *s == Sel::Exact(n))
                    .or_else(|| arms.iter().find(|(s, _)| *s == Sel::Cat(cat)))
                    .or_else(|| arms.iter().find(|(s, _)| *s == Sel::Cat("other")))
                    .map(|(_, b)| b);
                if let Some(b) = body {
                    render(b, cx, out);
                }
            }
            Node::Select { var, arms } => {
                let v = cx.arg(var).map(|a| a.to_string()).unwrap_or_default();
                let body = arms
                    .iter()
                    .find(|(s, _)| *s == v)
                    .or_else(|| arms.iter().find(|(s, _)| *s == "other"))
                    .map(|(_, b)| b);
                if let Some(b) = body {
                    render(b, cx, out);
                }
            }
        }
    }
}
