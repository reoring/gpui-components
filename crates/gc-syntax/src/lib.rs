//! Portable code syntax highlighting for editors, Markdown and diffs.
//!
//! [`highlight_code`] tokenises a code snippet with syntect's Sublime grammars (pure-Rust
//! `fancy-regex` engine, so it builds for wasm32) and reduces syntect's open-ended scope names to
//! the small, renderer-neutral [`CodeToken`] set the frontends colour. Platform-neutral.
#![forbid(unsafe_code)]

#[cfg(feature = "ui")]
mod palette;
#[cfg(feature = "ui")]
pub use palette::Palette;

use std::ops::Range;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use syntect::easy::ScopeRegionIterator;
use syntect::parsing::{
    ParseState, Scope, ScopeStack, SyntaxDefinition, SyntaxReference, SyntaxSet, SyntaxSetBuilder,
};
use syntect::util::LinesWithEndings;

/// Kind of a highlighted code token; the renderer maps each kind to a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CodeToken {
    Keyword,
    String,
    Comment,
    Number,
    Type,
    Function,
    Variable,
    Constant,
    Operator,
    Punctuation,
    Attribute,
}

/// The grammars bundled with syntect (built for lines that include their `\n`).
static BUNDLED: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);

/// Grammars for languages the bundled set lacks.
static EXTRA: LazyLock<SyntaxSet> = LazyLock::new(|| {
    let mut builder = SyntaxSetBuilder::new();
    let toml = SyntaxDefinition::load_from_str(
        include_str!("../syntaxes/TOML.sublime-syntax"),
        true,
        None,
    )
    .expect("the embedded TOML grammar is valid");
    builder.add(toml);
    builder.build()
});

/// Fence tokens without a grammar of their own, mapped to the closest one.
const ALIASES: &[(&str, &str)] = &[
    ("ts", "js"),
    ("typescript", "js"),
    ("tsx", "js"),
    ("jsx", "js"),
    ("mjs", "js"),
    ("cjs", "js"),
    ("shell", "bash"),
    ("console", "bash"),
    ("golang", "go"),
    ("csharp", "cs"),
];

/// Scope prefixes whose token covers everything nested in them (the outermost match wins), so a
/// string's quotes, a comment's `//` or a number's decimal point take the enclosing colour.
static DOMINANT: LazyLock<Vec<(Scope, CodeToken)>> = LazyLock::new(|| {
    rules(&[
        ("comment", CodeToken::Comment),
        ("string", CodeToken::String),
        ("meta.annotation", CodeToken::Attribute),
        ("constant.numeric", CodeToken::Number),
    ])
});

/// Scope prefixes in priority order; the innermost scope with a match decides the token.
static RULES: LazyLock<Vec<(Scope, CodeToken)>> = LazyLock::new(|| {
    rules(&[
        ("keyword.operator", CodeToken::Operator),
        ("keyword", CodeToken::Keyword),
        // Sublime grammars scope declaration keywords and built-in types alike as `storage.type`
        // (Rust: `fn`, `let`, `struct`, `u32`), so all of `storage` reads as a keyword.
        ("storage", CodeToken::Keyword),
        ("constant.numeric", CodeToken::Number),
        ("constant", CodeToken::Constant),
        ("entity.name.function", CodeToken::Function),
        ("support.function", CodeToken::Function),
        ("support.macro", CodeToken::Function),
        ("variable.function", CodeToken::Function),
        ("entity.name.type", CodeToken::Type),
        ("entity.name.class", CodeToken::Type),
        ("entity.name.struct", CodeToken::Type),
        ("entity.name.enum", CodeToken::Type),
        ("entity.name.trait", CodeToken::Type),
        ("entity.name.impl", CodeToken::Type),
        ("entity.name.interface", CodeToken::Type),
        ("entity.name.union", CodeToken::Type),
        ("entity.other.inherited-class", CodeToken::Type),
        ("support.type", CodeToken::Type),
        ("support.class", CodeToken::Type),
        ("entity.name.tag", CodeToken::Keyword),
        ("entity.other.attribute-name", CodeToken::Attribute),
        ("meta.attribute", CodeToken::Attribute),
        ("variable", CodeToken::Variable),
        ("punctuation", CodeToken::Punctuation),
    ])
});

fn rules(table: &[(&str, CodeToken)]) -> Vec<(Scope, CodeToken)> {
    table
        .iter()
        .map(|&(prefix, token)| {
            let scope = Scope::new(prefix).expect("scope prefixes are valid");
            (scope, token)
        })
        .collect()
}

/// Whether `language` (a fence info token such as `rust`, `rs`, `py`) has a grammar.
pub fn supports(language: &str) -> bool {
    find_syntax(language).is_some()
}

/// Byte ranges (relative to `code`) with their token kind, ascending, non-overlapping; adjacent
/// ranges of the same kind are merged and line breaks are never part of a range. Empty for unknown
/// languages.
pub fn highlight_code(language: &str, code: &str) -> Vec<(Range<usize>, CodeToken)> {
    let Some((set, syntax)) = find_syntax(language) else {
        return Vec::new();
    };
    let mut tokens: Vec<(Range<usize>, CodeToken)> = Vec::new();
    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut line_start = 0;
    for line in LinesWithEndings::from(code) {
        let Ok(ops) = state.parse_line(line, set) else {
            break;
        };
        let mut offset = line_start;
        // Each region follows the scope operation it is paired with.
        for (region, op) in ScopeRegionIterator::new(&ops, line) {
            if stack.apply(op).is_err() {
                return tokens;
            }
            let region = region.trim_end_matches(['\n', '\r']);
            if let Some(token) = classify(stack.as_slice())
                && !region.is_empty()
            {
                push(&mut tokens, offset..offset + region.len(), token);
            }
            offset += region.len();
        }
        line_start += line.len();
    }
    tokens
}

fn push(tokens: &mut Vec<(Range<usize>, CodeToken)>, range: Range<usize>, token: CodeToken) {
    match tokens.last_mut() {
        Some((last, kind)) if *kind == token && last.end == range.start => last.end = range.end,
        _ => tokens.push((range, token)),
    }
}

fn classify(stack: &[Scope]) -> Option<CodeToken> {
    stack
        .iter()
        .find_map(|scope| lookup(&DOMINANT, *scope))
        .or_else(|| stack.iter().rev().find_map(|scope| lookup(&RULES, *scope)))
}

fn lookup(rules: &[(Scope, CodeToken)], scope: Scope) -> Option<CodeToken> {
    rules
        .iter()
        .find(|(prefix, _)| prefix.is_prefix_of(scope))
        .map(|&(_, token)| token)
}

fn find_syntax(language: &str) -> Option<(&'static SyntaxSet, &'static SyntaxReference)> {
    let token = language.trim().to_ascii_lowercase();
    if token.is_empty() {
        return None;
    }
    let token = ALIASES
        .iter()
        .find(|(alias, _)| *alias == token)
        .map_or(token.as_str(), |(_, target)| target);
    [&*BUNDLED, &*EXTRA].into_iter().find_map(|set| {
        set.find_syntax_by_token(token)
            .or_else(|| set.find_syntax_by_extension(token))
            .filter(|syntax| syntax.name != "Plain Text")
            .map(|syntax| (set, syntax))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use CodeToken::*;

    /// The highlighted slices of `code` with their token kinds.
    fn tokens<'a>(language: &str, code: &'a str) -> Vec<(&'a str, CodeToken)> {
        highlight_code(language, code)
            .into_iter()
            .map(|(range, token)| (&code[range], token))
            .collect()
    }

    fn assert_well_formed(code: &str, spans: &[(Range<usize>, CodeToken)]) {
        for (range, _) in spans {
            assert!(
                range.start < range.end && range.end <= code.len(),
                "{range:?}"
            );
            assert!(code.is_char_boundary(range.start) && code.is_char_boundary(range.end));
            assert!(!code[range.clone()].contains('\n'), "{range:?}");
        }
        for pair in spans.windows(2) {
            assert!(pair[0].0.end <= pair[1].0.start, "{pair:?}");
            assert!(
                pair[0].0.end < pair[1].0.start || pair[0].1 != pair[1].1,
                "unmerged {pair:?}"
            );
        }
    }

    #[test]
    fn rust_keywords_strings_comments_and_functions() {
        let code =
            "fn main() {\n    let n: u32 = 42; // answer\n    println!(\"Hello, {n}\");\n}\n";
        let got = tokens("rust", code);
        for expected in [
            ("fn", Keyword),
            ("main", Function),
            ("let", Keyword),
            ("u32", Keyword),
            ("=", Operator),
            ("42", Number),
            ("// answer", Comment),
            ("println!", Function),
            ("\"Hello, {n}\"", String),
        ] {
            assert!(got.contains(&expected), "{expected:?} missing from {got:?}");
        }
        assert_well_formed(code, &highlight_code("rust", code));
    }

    #[test]
    fn rust_declarations_and_attributes() {
        let got = tokens(
            "rs",
            "#[derive(Debug)]\nstruct Point;\nconst OK: bool = true;\n",
        );
        assert!(got.contains(&("#[derive(Debug)]", Attribute)), "{got:?}");
        assert!(got.contains(&("struct", Keyword)), "{got:?}");
        assert!(got.contains(&("Point", Type)), "{got:?}");
        assert!(got.contains(&("true", Constant)), "{got:?}");
    }

    #[test]
    fn unknown_or_missing_language_is_empty() {
        assert!(highlight_code("no-such-language", "fn main() {}").is_empty());
        assert!(highlight_code("", "fn main() {}").is_empty());
        assert!(highlight_code("text", "fn main() {}").is_empty());
        assert!(!supports("no-such-language"));
        assert!(!supports(""));
    }

    #[test]
    fn fence_tokens_resolve_by_name_extension_and_alias() {
        for language in [
            "rust",
            "rs",
            "Rust",
            "js",
            "javascript",
            "ts",
            "typescript",
            "python",
            "py",
            "sh",
            "bash",
            "json",
            "toml",
            "yaml",
            "yml",
            "html",
            "css",
            "c",
            "cpp",
            "go",
            "java",
            "markdown",
            "md",
        ] {
            assert!(supports(language), "{language}");
        }
    }

    #[test]
    fn offsets_are_byte_correct_with_multibyte_text() {
        let code = "// 日本語のコメント\nlet s = \"こんにちは\"; let n = 1;\n";
        let spans = highlight_code("rust", code);
        assert_well_formed(code, &spans);
        let got: Vec<_> = spans
            .iter()
            .map(|(range, token)| (&code[range.clone()], *token))
            .collect();
        assert!(got.contains(&("// 日本語のコメント", Comment)), "{got:?}");
        assert!(got.contains(&("\"こんにちは\"", String)), "{got:?}");
        assert!(got.contains(&("1", Number)), "{got:?}");
        let string = code.find('"').unwrap();
        assert!(spans.contains(&(string..string + "\"こんにちは\"".len(), String)));
    }

    #[test]
    fn python_and_toml() {
        let got = tokens("python", "@cached\ndef f(a):\n    return a + 1.5  # done\n");
        for expected in [
            ("@cached", Attribute),
            ("def", Keyword),
            ("f", Function),
            ("return", Keyword),
            ("1.5", Number),
            ("# done", Comment),
        ] {
            assert!(got.contains(&expected), "{expected:?} missing from {got:?}");
        }

        let got = tokens(
            "toml",
            "[package]\nname = \"demo\" # crate\nversion = 1\nedition = true\n",
        );
        for expected in [
            ("package", Type),
            ("name", Variable),
            ("=", Operator),
            ("\"demo\"", String),
            ("# crate", Comment),
            ("1", Number),
            ("true", Constant),
        ] {
            assert!(got.contains(&expected), "{expected:?} missing from {got:?}");
        }
    }

    #[test]
    fn unterminated_input_and_missing_final_newline() {
        let code = "let s = \"open";
        let spans = highlight_code("rust", code);
        assert_well_formed(code, &spans);
        assert!(spans.contains(&(8..13, String)), "{spans:?}");
    }
}
