//! Spell checking for string literals in the script pane.
//!
//! Loads an embedded Hunspell en_US dictionary via `spellbook` and checks words inside
//! double-quoted and single-quoted strings. Produces `Diagnostic` entries that the
//! editor underlines and shows on hover.

use iced_code_editor::{Diagnostic, DiagnosticSeverity, LspPosition, LspRange};

const AFF: &str = include_str!("../data/en_US.aff");
const DIC: &str = include_str!("../data/en_US.dic");

/// Minimum word length to flag (skip "a", "I", short tokens that are likely variables).
const MIN_LEN: usize = 3;

pub struct SpellChecker {
    dict: spellbook::Dictionary,
}

impl SpellChecker {
    pub fn new() -> Self {
        let dict = spellbook::Dictionary::new(AFF, DIC)
            .expect("bundled en_US dictionary must parse");
        Self { dict }
    }

    /// Scans `text` for string literals and returns diagnostics for misspelled words.
    pub fn check_script(&self, text: &str) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        let mut line_idx: usize = 0;

        for raw_line in text.split('\n') {
            for span in string_spans(raw_line) {
                for (col, word) in words_in(&span.content) {
                    let len = word.chars().count();
                    if len < MIN_LEN {
                        continue;
                    }
                    // Skip all-caps (acronyms), things with digits, or starting with $
                    if word.chars().all(|c| c.is_ascii_uppercase())
                        || word.chars().any(|c| c.is_ascii_digit())
                        || word.starts_with('-')
                        || word.starts_with('$')
                    {
                        continue;
                    }
                    if !self.dict.check(&word) {
                        diags.push(Diagnostic::new(
                            LspRange {
                                start: LspPosition {
                                    line: line_idx as u32,
                                    character: (span.line_offset + col) as u32,
                                },
                                end: LspPosition {
                                    line: line_idx as u32,
                                    character: (span.line_offset + col + len) as u32,
                                },
                            },
                            DiagnosticSeverity::Hint,
                            format!("Possible spelling error: {word}"),
                        ));
                    }
                }
            }
            line_idx += 1;
        }
        diags
    }
}

/// A substring that lives inside quotes on one line.
struct StrSpan {
    line_offset: usize,
    content: String,
}

/// Extracts quoted string spans from a single line. Handles `"...$var..."` and `'...'`.
/// Does not handle here-strings (multi-line @"..."@) — those are rare in short scripts.
fn string_spans(line: &str) -> Vec<StrSpan> {
    let mut spans = Vec::new();
    let bytes: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < bytes.len() {
        // Skip comments
        if bytes[i] == '#' {
            break;
        }
        // Skip backtick escape
        if bytes[i] == '`' {
            i += 2;
            continue;
        }

        let quote = bytes[i];
        if quote != '"' && quote != '\'' {
            i += 1;
            continue;
        }

        let start = i;
        i += 1;
        let content_start = i;

        while i < bytes.len() {
            if bytes[i] == '`' {
                i += 2;
                continue;
            }
            if bytes[i] == quote {
                break;
            }
            i += 1;
        }

        if i < bytes.len() && bytes[i] == quote {
            let content: String = bytes[content_start..i].iter().collect();
            spans.push(StrSpan {
                line_offset: start + 1,
                content,
            });
            i += 1;
        } else {
            // Unterminated string on this line — skip rest
            break;
        }
    }

    spans
}

/// Extracts words and their column positions from a string. Words are sequences of
/// alphabetic characters (plus hyphens/apostrophes that are internal).
fn words_in(s: &str) -> Vec<(usize, String)> {
    let mut results = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // Skip non-alpha characters (including $variable references)
        if !chars[i].is_alphabetic() {
            i += 1;
            continue;
        }

        let word_start = i;
        while i < chars.len() && (chars[i].is_alphabetic() || chars[i] == '\'' || chars[i] == '-') {
            i += 1;
        }

        let word: String = chars[word_start..i].iter().collect();
        // Skip trailing hyphens/apostrophes (they're not part of the word)
        let trimmed = word.trim_end_matches(['-', '\'']);
        if !trimmed.is_empty() {
            // Skip $variables and interpolated expressions like $($x) or ${x}
            let before = if word_start > 0 { chars[word_start - 1] } else { ' ' };
            if before == '$' || before == '{' || before == '(' {
                continue;
            }
            results.push((word_start, trimmed.to_string()));
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_spans_extracts_double_quoted() {
        let spans = string_spans(r#"Write-Host "hello world""#);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content, "hello world");
    }

    #[test]
    fn string_spans_extracts_single_quoted() {
        let spans = string_spans(r"$msg = 'the anser is'");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content, "the anser is");
    }

    #[test]
    fn words_in_finds_words_with_positions() {
        let words = words_in("hello $name world");
        assert_eq!(words[0], (0, "hello".into()));
        // $name is skipped (preceded by $)
        assert_eq!(words[1], (12, "world".into()));
    }

    #[test]
    fn misspelled_word_in_string_produces_diagnostic() {
        let checker = SpellChecker::new();
        let script = r#"Write-Host "The anser is correct""#;
        let diags = checker.check_script(script);
        // "anser" should be flagged as misspelled
        assert!(
            diags.iter().any(|d| d.message.contains("anser")),
            "Expected a diagnostic for 'anser', got: {:?}",
            diags.iter().map(|d| &d.message).collect::<Vec<_>>()
        );
    }

    #[test]
    fn correctly_spelled_words_produce_no_diagnostics() {
        let checker = SpellChecker::new();
        let script = r#"Write-Host "The answer is correct""#;
        let diags = checker.check_script(script);
        assert!(
            diags.is_empty(),
            "Expected no diagnostics for correct text, got: {:?}",
            diags.iter().map(|d| &d.message).collect::<Vec<_>>()
        );
    }
}
