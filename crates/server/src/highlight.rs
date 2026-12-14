//! Syntax coloring for code shown in the document viewer and the notes preview (#25).
//!
//! A small hand-written tokenizer, no dependency and no script in the page: it turns
//! source text into HTML where every piece of text is escaped and the only markup is
//! `<span class="tok-*">`. The result still goes through the ammonia sanitizer, which
//! allows exactly those class names on `span`. Supported: Rust, Python, JavaScript,
//! TypeScript, shell, TOML, JSON and YAML. Anything else gets no coloring.

use crate::documents_view::escape_html;

/// Class names the sanitizer lets through on `span`.
pub const TOKEN_CLASSES: [&str; 9] = [
    "tok-kw", "tok-str", "tok-num", "tok-com", "tok-ty", "tok-fn", "tok-key", "tok-attr", "tok-var",
];

/// Code longer than this is shown without coloring (keeps rendering cheap).
const MAX_CHARS: usize = 200_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Code,
    Json,
    Yaml,
    Toml,
}

struct Spec {
    mode: Mode,
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [char],
    triple_quotes: bool,
    keywords: &'static [&'static str],
    literals: &'static [&'static str],
    capital_types: bool,
    calls: bool,
    dollar_vars: bool,
    rust: bool,
}

const RUST: Spec = Spec {
    mode: Mode::Code,
    line_comments: &["//"],
    block_comment: Some(("/*", "*/")),
    quotes: &['"', '\''],
    triple_quotes: false,
    keywords: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
        "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "type",
        "unsafe", "use", "where", "while",
    ],
    literals: &["true", "false", "None", "Some", "Ok", "Err"],
    capital_types: true,
    calls: true,
    dollar_vars: false,
    rust: true,
};

const PYTHON: Spec = Spec {
    mode: Mode::Code,
    line_comments: &["#"],
    block_comment: None,
    quotes: &['"', '\''],
    triple_quotes: true,
    keywords: &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
        "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
        "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with",
        "yield",
    ],
    literals: &["True", "False", "None"],
    capital_types: true,
    calls: true,
    dollar_vars: false,
    rust: false,
};

const JS: Spec = Spec {
    mode: Mode::Code,
    line_comments: &["//"],
    block_comment: Some(("/*", "*/")),
    quotes: &['"', '\'', '`'],
    triple_quotes: false,
    keywords: &[
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "default",
        "delete",
        "do",
        "else",
        "export",
        "extends",
        "finally",
        "for",
        "from",
        "function",
        "if",
        "import",
        "in",
        "instanceof",
        "let",
        "new",
        "of",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "try",
        "typeof",
        "var",
        "void",
        "while",
        "yield",
    ],
    literals: &["true", "false", "null", "undefined", "NaN"],
    capital_types: true,
    calls: true,
    dollar_vars: false,
    rust: false,
};

const TS: Spec = Spec {
    keywords: &[
        "abstract",
        "as",
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "declare",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "export",
        "extends",
        "finally",
        "for",
        "from",
        "function",
        "if",
        "implements",
        "import",
        "in",
        "instanceof",
        "interface",
        "let",
        "namespace",
        "new",
        "of",
        "private",
        "protected",
        "public",
        "readonly",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "try",
        "type",
        "typeof",
        "var",
        "void",
        "while",
        "yield",
    ],
    ..JS
};

const SHELL: Spec = Spec {
    mode: Mode::Code,
    line_comments: &["#"],
    block_comment: None,
    quotes: &['"', '\''],
    triple_quotes: false,
    keywords: &[
        "case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function", "if",
        "in", "local", "return", "set", "then", "unset", "until", "while",
    ],
    literals: &["true", "false"],
    capital_types: false,
    calls: false,
    dollar_vars: true,
    rust: false,
};

const TOML: Spec = Spec {
    mode: Mode::Toml,
    line_comments: &["#"],
    block_comment: None,
    quotes: &['"', '\''],
    triple_quotes: true,
    keywords: &[],
    literals: &["true", "false"],
    capital_types: false,
    calls: false,
    dollar_vars: false,
    rust: false,
};

const JSON: Spec = Spec {
    mode: Mode::Json,
    line_comments: &["//"],
    block_comment: Some(("/*", "*/")),
    quotes: &['"'],
    triple_quotes: false,
    keywords: &[],
    literals: &["true", "false", "null"],
    capital_types: false,
    calls: false,
    dollar_vars: false,
    rust: false,
};

const YAML: Spec = Spec {
    mode: Mode::Yaml,
    line_comments: &["#"],
    block_comment: None,
    quotes: &['"', '\''],
    triple_quotes: false,
    keywords: &[],
    literals: &["true", "false", "null", "yes", "no"],
    capital_types: false,
    calls: false,
    dollar_vars: false,
    rust: false,
};

fn spec_for(lang: &str) -> Option<&'static Spec> {
    Some(match lang {
        "rust" | "rs" => &RUST,
        "python" | "py" => &PYTHON,
        "javascript" | "js" | "jsx" | "mjs" | "cjs" => &JS,
        "typescript" | "ts" | "tsx" => &TS,
        "bash" | "sh" | "shell" | "zsh" | "console" => &SHELL,
        "toml" => &TOML,
        "json" | "jsonc" | "json5" => &JSON,
        "yaml" | "yml" => &YAML,
        _ => return None,
    })
}

struct Out {
    html: String,
    plain: String,
}

impl Out {
    fn flush(&mut self) {
        if !self.plain.is_empty() {
            self.html.push_str(&escape_html(&self.plain));
            self.plain.clear();
        }
    }
    fn token(&mut self, class: &str, text: &str) {
        self.flush();
        self.html.push_str("<span class=\"");
        self.html.push_str(class);
        self.html.push_str("\">");
        self.html.push_str(&escape_html(text));
        self.html.push_str("</span>");
    }
}

fn starts(chars: &[char], at: usize, pat: &str) -> bool {
    pat.chars()
        .enumerate()
        .all(|(k, c)| chars.get(at + k) == Some(&c))
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Color `code` as `lang` (a fence info string or an extension). `None` when the
/// language is unknown or the text is too long; the caller then shows plain text.
/// Every character of `code` is escaped; the only markup is `span.tok-*`.
pub fn highlight(lang: &str, code: &str) -> Option<String> {
    let spec = spec_for(&lang.trim().to_ascii_lowercase())?;
    let chars: Vec<char> = code.chars().collect();
    if chars.len() > MAX_CHARS {
        return None;
    }
    let mut out = Out {
        html: String::with_capacity(code.len() * 2),
        plain: String::new(),
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let line_start = i == 0 || chars[i - 1] == '\n';

        // YAML / TOML: keys and [sections] at the start of a line.
        if line_start && matches!(spec.mode, Mode::Yaml | Mode::Toml) {
            let mut j = i;
            while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
                j += 1;
            }
            if spec.mode == Mode::Yaml {
                while starts(&chars, j, "- ") {
                    j += 2;
                    while j < chars.len() && chars[j] == ' ' {
                        j += 1;
                    }
                }
            }
            if spec.mode == Mode::Toml && chars.get(j) == Some(&'[') {
                let mut k = j;
                while k < chars.len() && chars[k] != '\n' && chars[k] != '#' {
                    k += 1;
                }
                out.plain.extend(&chars[i..j]);
                let section: String = chars[j..k].iter().collect();
                out.token("tok-ty", section.trim_end());
                out.plain.push_str(&section[section.trim_end().len()..]);
                i = k;
                continue;
            }
            let mut k = j;
            while k < chars.len() && (is_ident(chars[k]) || matches!(chars[k], '.' | '-')) {
                k += 1;
            }
            let mut after = k;
            while chars.get(after) == Some(&' ') {
                after += 1;
            }
            let sep = chars.get(after).copied();
            let is_key = k > j
                && match spec.mode {
                    Mode::Yaml => {
                        sep == Some(':')
                            && matches!(
                                chars.get(after + 1),
                                None | Some(' ') | Some('\n') | Some('\r')
                            )
                    }
                    _ => sep == Some('=') && chars.get(after + 1) != Some(&'='),
                };
            if is_key {
                out.plain.extend(&chars[i..j]);
                out.token("tok-key", &chars[j..k].iter().collect::<String>());
                i = k;
                continue;
            }
        }

        // Comments.
        let prev_ok = i == 0 || chars[i - 1].is_whitespace() || chars[i - 1] == ';';
        if let Some(prefix) = spec.line_comments.iter().find(|p| starts(&chars, i, p)) {
            // `#` only starts a comment after a space in shell/YAML/TOML (`$#`, `a#b`, URLs).
            if *prefix != "#" || prev_ok {
                let mut k = i;
                while k < chars.len() && chars[k] != '\n' {
                    k += 1;
                }
                out.token("tok-com", &chars[i..k].iter().collect::<String>());
                i = k;
                continue;
            }
        }
        if let Some((open, close)) = spec.block_comment
            && starts(&chars, i, open)
        {
            let mut k = i + open.len();
            while k < chars.len() && !starts(&chars, k, close) {
                k += 1;
            }
            k = (k + close.len()).min(chars.len());
            out.token("tok-com", &chars[i..k].iter().collect::<String>());
            i = k;
            continue;
        }

        // Rust attributes: #[derive(..)], #![allow(..)].
        if spec.rust && c == '#' && (starts(&chars, i, "#[") || starts(&chars, i, "#![")) {
            let mut k = i;
            while k < chars.len() && chars[k] != ']' && chars[k] != '\n' {
                k += 1;
            }
            let end = if chars.get(k) == Some(&']') { k + 1 } else { k };
            out.token("tok-attr", &chars[i..end].iter().collect::<String>());
            i = end;
            continue;
        }

        // Strings (and Rust lifetimes / char literals).
        if spec.quotes.contains(&c) {
            if spec.rust && c == '\'' {
                let escaped = chars.get(i + 1) == Some(&'\\');
                let is_char = escaped || chars.get(i + 2) == Some(&'\'');
                if !is_char {
                    let mut k = i + 1;
                    while k < chars.len() && is_ident(chars[k]) {
                        k += 1;
                    }
                    out.token("tok-ty", &chars[i..k].iter().collect::<String>());
                    i = k.max(i + 1);
                    continue;
                }
            }
            let triple = spec.triple_quotes && starts(&chars, i, &c.to_string().repeat(3));
            let mut k = i + if triple { 3 } else { 1 };
            loop {
                match chars.get(k) {
                    None => break,
                    Some('\\') if c != '\'' || spec.mode != Mode::Toml => k += 2,
                    Some(&q)
                        if q == c && (!triple || starts(&chars, k, &c.to_string().repeat(3))) =>
                    {
                        k += if triple { 3 } else { 1 };
                        break;
                    }
                    Some('\n') if !triple && c != '`' && !spec.rust => break,
                    Some('\n') if !triple && c == '\'' => break,
                    _ => k += 1,
                }
            }
            let k = k.min(chars.len());
            let text: String = chars[i..k].iter().collect();
            let mut after = k;
            while matches!(chars.get(after), Some(' ') | Some('\t')) {
                after += 1;
            }
            let key = spec.mode == Mode::Json && chars.get(after) == Some(&':');
            out.token(if key { "tok-key" } else { "tok-str" }, &text);
            i = k;
            continue;
        }

        // Shell variables.
        if spec.dollar_vars && c == '$' {
            let mut k = i + 1;
            if chars.get(k) == Some(&'{') {
                while k < chars.len() && chars[k] != '}' && chars[k] != '\n' {
                    k += 1;
                }
                k = (k + 1).min(chars.len());
            } else {
                while k < chars.len()
                    && (is_ident(chars[k])
                        || (k == i + 1 && matches!(chars[k], '?' | '#' | '@' | '*' | '!')))
                {
                    k += 1;
                }
            }
            if k > i + 1 {
                out.token("tok-var", &chars[i..k].iter().collect::<String>());
                i = k;
                continue;
            }
        }

        // Numbers (not inside an identifier).
        if c.is_ascii_digit() && (i == 0 || !is_ident(chars[i - 1])) {
            let mut k = i;
            while k < chars.len()
                && (chars[k].is_ascii_alphanumeric()
                    || chars[k] == '_'
                    || (chars[k] == '.' && chars.get(k + 1).is_some_and(|d| d.is_ascii_digit())))
            {
                k += 1;
            }
            out.token("tok-num", &chars[i..k].iter().collect::<String>());
            i = k;
            continue;
        }

        // Words.
        if c.is_alphabetic() || c == '_' || (c == '$' && !spec.dollar_vars && spec.calls) {
            let mut k = i + 1;
            while k < chars.len() && (is_ident(chars[k]) || chars[k] == '$') {
                k += 1;
            }
            let word: String = chars[i..k].iter().collect();
            let next = chars.get(k).copied();
            let class = if spec.keywords.contains(&word.as_str()) {
                Some("tok-kw")
            } else if spec.literals.contains(&word.as_str()) {
                Some("tok-num")
            } else if spec.calls && (next == Some('(') || (spec.rust && next == Some('!'))) {
                Some("tok-fn")
            } else if spec.capital_types && c.is_uppercase() {
                Some("tok-ty")
            } else {
                None
            };
            match class {
                Some(class) => out.token(class, &word),
                None => out.plain.push_str(&word),
            }
            i = k;
            continue;
        }

        out.plain.push(c);
        i += 1;
    }
    out.flush();
    Some(out.html)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(html: &str, class: &str, text: &str) -> bool {
        html.contains(&format!("<span class=\"{class}\">{text}</span>"))
    }

    #[test]
    fn rust_tokens() {
        let h = highlight(
            "rust",
            "#[derive(Debug)]\nfn main() { let x: Vec<u8> = 42; // fin\n println!(\"hi\"); }",
        )
        .unwrap();
        assert!(has(&h, "tok-attr", "#[derive(Debug)]"), "{h}");
        assert!(has(&h, "tok-kw", "fn"), "{h}");
        assert!(has(&h, "tok-fn", "main"), "{h}");
        assert!(has(&h, "tok-ty", "Vec"), "{h}");
        assert!(has(&h, "tok-num", "42"), "{h}");
        assert!(has(&h, "tok-com", "// fin"), "{h}");
        assert!(has(&h, "tok-str", "&quot;hi&quot;"), "{h}");
        assert!(has(&h, "tok-fn", "println"), "{h}");
        // A lifetime is not the start of a string.
        let h = highlight("rs", "fn a<'a>(x: &'a str) -> &'a str { x }").unwrap();
        assert!(has(&h, "tok-ty", "&#39;a"), "{h}");
        assert!(!h.contains("tok-str"), "{h}");
    }

    #[test]
    fn python_js_shell() {
        let h = highlight(
            "py",
            "def f(a):\n    \"\"\"doc\n    more\"\"\"\n    return None  # fin",
        )
        .unwrap();
        assert!(
            has(&h, "tok-kw", "def") && has(&h, "tok-kw", "return"),
            "{h}"
        );
        assert!(
            has(
                &h,
                "tok-str",
                "&quot;&quot;&quot;doc\n    more&quot;&quot;&quot;"
            ),
            "{h}"
        );
        assert!(has(&h, "tok-com", "# fin"), "{h}");
        let h = highlight(
            "typescript",
            "const n: number = 1; /* c */ export class A {}",
        )
        .unwrap();
        assert!(
            has(&h, "tok-kw", "const") && has(&h, "tok-num", "1") && has(&h, "tok-com", "/* c */"),
            "{h}"
        );
        let h = highlight("bash", "for f in $FILES; do echo \"${f}\" # x\ndone\nls $#").unwrap();
        assert!(
            has(&h, "tok-kw", "for") && has(&h, "tok-var", "$FILES"),
            "{h}"
        );
        assert!(has(&h, "tok-str", "&quot;${f}&quot;"), "{h}");
        assert!(has(&h, "tok-var", "$#"), "{h}");
        assert!(!has(&h, "tok-com", "#"), "`$#` is not a comment: {h}");
    }

    #[test]
    fn data_formats() {
        let h = highlight("json", "{\"a\": [1, true, null], \"b\": \"x\"}").unwrap();
        assert!(
            has(&h, "tok-key", "&quot;a&quot;") && has(&h, "tok-key", "&quot;b&quot;"),
            "{h}"
        );
        assert!(
            has(&h, "tok-num", "true") && has(&h, "tok-str", "&quot;x&quot;"),
            "{h}"
        );
        let h = highlight("toml", "[server]\nport = 8787 # p\nname = \"x\"").unwrap();
        assert!(
            has(&h, "tok-ty", "[server]")
                && has(&h, "tok-key", "port")
                && has(&h, "tok-num", "8787"),
            "{h}"
        );
        let h = highlight(
            "yaml",
            "name: helvyx\nitems:\n  - id: 1\n  - url: http://x/#a\n",
        )
        .unwrap();
        assert!(
            has(&h, "tok-key", "name") && has(&h, "tok-key", "id") && has(&h, "tok-num", "1"),
            "{h}"
        );
        assert!(
            !h.contains("tok-com"),
            "`#` inside a URL is not a comment: {h}"
        );
    }

    #[test]
    fn double_quoted_strings_end_at_the_newline_outside_rust() {
        // A missing closing quote must not swallow the next line (py, js, sh, json, yaml).
        // Quotes are escaped in the output, so the expected text uses &quot;.
        for lang in ["py", "js", "sh", "json", "yaml"] {
            let h = highlight(lang, "x = \"abc\ny = 2").unwrap();
            assert!(has(&h, "tok-str", "&quot;abc"), "{lang}: {h}");
            assert!(
                h.contains("\ny = "),
                "{lang}: `y` must stay outside the string: {h}"
            );
        }
        // Rust strings may span lines.
        let rust = highlight("rs", "let s = \"abc\ndef\";").unwrap();
        assert!(has(&rust, "tok-str", "&quot;abc\ndef&quot;"), "{rust}");
        // Python triple quotes and JS template literals still span lines.
        let py = highlight("py", "s = \"\"\"abc\ndef\"\"\"").unwrap();
        assert!(
            has(
                &py,
                "tok-str",
                "&quot;&quot;&quot;abc\ndef&quot;&quot;&quot;"
            ),
            "{py}"
        );
        let js = highlight("js", "let s = `abc\ndef`;").unwrap();
        assert!(has(&js, "tok-str", "`abc\ndef`"), "{js}");
    }

    #[test]
    fn code_content_never_becomes_markup() {
        let evil = "let a = \"</span><script>alert(1)</script>\"; // <img src=x onerror=alert(1)>";
        for lang in ["rust", "js", "py", "sh", "toml", "json", "yaml"] {
            let h = highlight(lang, evil).unwrap();
            assert!(!h.contains("<script") && !h.contains("<img"), "{lang}: {h}");
            // Only our own spans exist.
            let mut rest = h.as_str();
            while let Some(at) = rest.find('<') {
                let tag = &rest[at..];
                assert!(
                    tag.starts_with("</span>") || tag.starts_with("<span class=\"tok-"),
                    "{lang}: stray tag in {h}"
                );
                rest = &tag[1..];
            }
        }
    }

    #[test]
    fn unknown_language_and_huge_input_are_left_plain() {
        assert!(highlight("cobol", "x").is_none());
        assert!(highlight("rust", &"a".repeat(MAX_CHARS + 1)).is_none());
        assert!(
            highlight("YAML", "a: 1").is_some()
                && highlight(" rs ", "fn").is_some()
                && highlight("html", "x").is_none()
        );
    }
}
