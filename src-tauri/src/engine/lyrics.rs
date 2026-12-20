//! Pipeline results and romanization as the UI's lyrics type.

use crate::contract::*;
use anacrusis_core::lyrics::romanize::{self, RomanLine};
use anacrusis_core::lyrics::{CachedLyrics, LyricLine as SourceLine, WordSeg};
use std::time::Duration;

/// The pipeline says where lyrics came from only through the credit line.
fn source_of(credit: Option<&str>) -> &'static str {
    match credit {
        Some(c) if c.contains("Spicy") => "spicy",
        Some(c) if c.contains("NetEase") => "netease",
        Some(c) if c.contains("Kugou") => "kugou",
        Some(c) if c.contains("Unison") => "unison",
        Some(c) if c.contains("AMLL") => "amll",
        _ => "",
    }
}

/// Without romanization; see `romanize` for the second pass.
pub fn from_cached(cached: CachedLyrics) -> Lyrics {
    match cached {
        CachedLyrics::Synced {
            lines,
            words,
            credit,
        } => {
            let lines: Vec<LyricLine> = lines
                .into_iter()
                .enumerate()
                .map(|(i, (start, text))| {
                    let words = words.get(i).cloned().unwrap_or_default();
                    LyricLine {
                        start,
                        end: words.last().map(|w: &WordSeg| w.end),
                        text,
                        words,
                        romanized: None,
                    }
                })
                .collect();
            Lyrics::Synced {
                word_synced: lines.iter().any(|l| !l.words.is_empty()),
                source: source_of(credit.as_deref()).to_string(),
                credit,
                lines,
            }
        }
        CachedLyrics::Plain { text } => Lyrics::Plain {
            source: String::new(),
            credit: None,
            text,
            romanized: None,
        },
        CachedLyrics::Instrumental => Lyrics::Instrumental,
        CachedLyrics::NotFound => Lyrics::NotFound,
    }
}

pub fn has_cjk(lyrics: &Lyrics) -> bool {
    match lyrics {
        Lyrics::Synced { lines, .. } => lines.iter().any(|l| romanize::has_cjk(&l.text)),
        Lyrics::Plain { text, .. } => romanize::has_cjk(text),
        _ => false,
    }
}

/// Fills in the romanized forms. Slow the first time (the Japanese
/// dictionary), so call it off the async threads.
pub fn romanized(mut lyrics: Lyrics) -> Lyrics {
    match &mut lyrics {
        Lyrics::Synced { lines, .. } => {
            let source: Vec<SourceLine> = lines
                .iter()
                .map(|l| SourceLine {
                    timestamp: Duration::from_secs_f64(l.start.max(0.0)),
                    text: l.text.clone(),
                    words: l.words.clone(),
                })
                .collect();
            for (line, roman) in lines
                .iter_mut()
                .zip(romanize::romanize_lyric_lines(&source))
            {
                line.romanized = roman.map(|RomanLine { text, words }| Romanized { text, words });
            }
        }
        Lyrics::Plain {
            text, romanized, ..
        } => {
            let lines = romanize::romanize_plain_lines(text);
            // Lines with nothing to romanize keep their own text.
            let joined = text
                .lines()
                .zip(lines)
                .map(|(original, roman)| roman.map_or_else(|| original.to_string(), |r| r.text))
                .collect::<Vec<_>>()
                .join("\n");
            *romanized = Some(joined);
        }
        _ => {}
    }
    lyrics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synced(text: &str, words: Vec<Vec<WordSeg>>, credit: Option<&str>) -> Lyrics {
        from_cached(CachedLyrics::Synced {
            lines: vec![(1.0, text.into()), (5.0, "two".into())],
            words,
            credit: credit.map(Into::into),
        })
    }

    #[test]
    fn word_timing_marks_the_sheet_and_ends_its_lines() {
        let word = WordSeg {
            text: "one".into(),
            start: 1.0,
            end: 2.5,
        };
        let Lyrics::Synced {
            word_synced,
            source,
            lines,
            ..
        } = synced("one", vec![vec![word], vec![]], Some("Kugou"))
        else {
            panic!("not synced")
        };
        assert!(word_synced);
        assert_eq!(source, "kugou");
        assert_eq!((lines[0].end, lines[1].end), (Some(2.5), None));
    }

    #[test]
    fn a_line_only_sheet_is_not_word_synced() {
        assert!(matches!(
            synced("one", Vec::new(), None),
            Lyrics::Synced {
                word_synced: false,
                ..
            }
        ));
    }

    #[test]
    fn cjk_lines_gain_a_romanized_form_and_latin_ones_do_not() {
        let lyrics = synced("\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}", Vec::new(), None);
        assert!(has_cjk(&lyrics));
        let Lyrics::Synced { lines, .. } = romanized(lyrics) else {
            panic!("not synced")
        };
        assert!(lines[0].romanized.is_some());
        assert_eq!(lines[1].romanized, None);
        assert!(!has_cjk(&synced("one", Vec::new(), None)));
    }

    #[test]
    fn plain_lyrics_romanize_line_by_line_keeping_the_latin_ones() {
        let lyrics = from_cached(CachedLyrics::Plain {
            text: "\u{3053}\u{3093}\nhello".into(),
        });
        let Lyrics::Plain { romanized: r, .. } = romanized(lyrics) else {
            panic!("not plain")
        };
        let r = r.unwrap();
        assert_eq!(r.lines().nth(1), Some("hello"));
        assert!(r.lines().next().unwrap().is_ascii());
    }
}
