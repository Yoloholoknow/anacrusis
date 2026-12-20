use super::{LyricLine, timed};
use std::time::Duration;

const MAX_TAGS_PER_LINE: usize = 32;
const MAX_LINES: usize = 10_000;
/// An unterminated last word ends at the next line, but never runs longer.
const MAX_LAST_WORD_SECS: f64 = 5.0;

/// Parses LRC-format synced lyrics. Metadata tags (`[ar:]`, `[ti:]`,
/// `[length:]`, etc.) are silently skipped -- only tags matching
/// `mm:ss(.frac)?` are treated as timestamps. A line may carry multiple
/// timestamp tags (repeated chorus lines share one text). Output is sorted
/// ascending by timestamp so callers can binary-search it.
///
/// Enhanced LRC `<mm:ss.xx>` word tags are removed from the text and become
/// the line's `words`.
///
/// The input is remote, so output is bounded: a line repeats its text once
/// per timestamp tag, and unbounded tags would multiply a long text.
pub fn parse_lrc(input: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();

    for raw_line in input.split('\n') {
        let raw_line = raw_line.trim_end_matches('\r');
        let mut rest = raw_line;
        let mut timestamps = Vec::new();

        while let Some(tag) = rest.strip_prefix('[') {
            let Some(end) = tag.find(']') else { break };
            let tag_content = &tag[..end];
            if let Some(ts) = parse_timestamp_tag(tag_content)
                && timestamps.len() < MAX_TAGS_PER_LINE
            {
                timestamps.push(ts);
            }
            rest = &tag[end + 1..];
        }

        if timestamps.is_empty() {
            continue;
        }

        let first = timestamps[0].as_secs_f64();
        let (text, words) = split_word_tags(rest.trim(), first);
        for ts in timestamps {
            if lines.len() >= MAX_LINES {
                break;
            }
            // A repeated line's word times are written for its first use.
            let shift = ts.as_secs_f64() - first;
            let mut words = words.clone();
            for word in &mut words {
                word.start = (word.start + shift).max(0.0);
                if word.end >= 0.0 {
                    word.end = (word.end + shift).max(0.0);
                }
            }
            lines.push(LyricLine {
                timestamp: ts,
                text: text.clone(),
                words,
            });
        }
    }

    lines.sort_by_key(|a| a.timestamp);
    // Close words that had no end tag (marked with a negative end).
    let starts: Vec<f64> = lines.iter().map(|l| l.timestamp.as_secs_f64()).collect();
    for (i, line) in lines.iter_mut().enumerate() {
        let next = starts[i + 1..].iter().find(|&&t| t > starts[i]);
        if let Some(word) = line.words.last_mut()
            && word.end < 0.0
        {
            let cap = word.start + MAX_LAST_WORD_SECS;
            let end = next.map_or(word.start + 2.0, |&t| t.min(cap));
            word.end = end.max(word.start);
        }
    }
    lines
}

/// Splits `<mm:ss.xx>` word tags out of a line. Without any, the text is
/// returned untouched. A `<...>` that is not a timestamp is ordinary text. An
/// unterminated last word gets a negative end for the caller to fill in.
fn split_word_tags(body: &str, line_start: f64) -> (String, Vec<super::WordSeg>) {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut start = line_start;
    let mut tagged = false;
    let mut rest = body;
    while let Some(at) = rest.find('<') {
        let after = &rest[at + 1..];
        let tag = after
            .bytes()
            .take(16)
            .position(|b| b == b'>')
            .and_then(|end| Some((end, parse_timestamp_tag(&after[..end])?)));
        let Some((end, time)) = tag else {
            piece.push_str(&rest[..=at]);
            rest = after;
            continue;
        };
        piece.push_str(&rest[..at]);
        let time = time.as_secs_f64();
        pieces.push((std::mem::take(&mut piece), start, time));
        start = time;
        tagged = true;
        rest = &after[end + 1..];
    }
    if !tagged {
        return (body.to_string(), Vec::new());
    }
    piece.push_str(rest);
    let open_ended = !piece.trim().is_empty();
    pieces.push((piece, start, start));
    let (text, mut words) = timed::assemble(pieces);
    if open_ended && let Some(last) = words.last_mut() {
        last.end = -1.0;
    }
    (text, words)
}

/// Parses a `mm:ss(.frac)?` tag body into a Duration. Returns `None` for
/// anything else (metadata tags like `ar:Radiohead` or `length:03:59`).
fn parse_timestamp_tag(tag: &str) -> Option<Duration> {
    let (mm_str, ss_frac_str) = tag.split_once(':')?;
    let minutes: u64 = mm_str.parse().ok()?;
    let seconds: f64 = ss_frac_str.parse().ok()?;
    // Lyrics are remote input: `inf`, `NaN` and negatives parse as f64 but
    // would make `from_secs_f64` panic.
    Duration::try_from_secs_f64(minutes as f64 * 60.0 + seconds).ok()
}

#[cfg(test)]
mod parse_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn non_finite_or_negative_timestamps_are_skipped_not_a_panic() {
        let input = "[00:inf] a\n[00:NaN] b\n[00:-5] c\n[00:01.00] ok";
        let lines = parse_lrc(input);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "ok");
    }

    #[test]
    fn a_line_cannot_multiply_its_text_by_unbounded_tags() {
        let input = format!("{}text", "[00:01.00]".repeat(100_000));
        assert_eq!(parse_lrc(&input).len(), MAX_TAGS_PER_LINE);
    }

    #[test]
    fn total_lines_are_capped() {
        let input = "[00:01.00]x\n".repeat(MAX_LINES + 500);
        assert_eq!(parse_lrc(&input).len(), MAX_LINES);
    }

    #[test]
    fn parses_basic_two_line_lrc() {
        let input =
            "[00:19.16] Paper boats along the river\n[00:24.09] Waiting for the morning light";
        let lines = parse_lrc(input);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].timestamp, Duration::from_secs_f64(19.16));
        assert_eq!(lines[0].text, "Paper boats along the river");
        assert_eq!(lines[1].timestamp, Duration::from_secs_f64(24.09));
        assert_eq!(lines[1].text, "Waiting for the morning light");
    }

    #[test]
    fn skips_metadata_tags_that_arent_timestamps() {
        let input = "[ar:Someone]\n[al:Some Album]\n[ti:Some Song]\n[length:03:59]\n[00:19.16] Paper boats along the river";
        let lines = parse_lrc(input);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Paper boats along the river");
    }

    #[test]
    fn multiple_timestamps_share_one_lyric_line() {
        let input = "[00:10.00][00:20.00] repeated chorus line";
        let lines = parse_lrc(input);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].timestamp, Duration::from_secs(10));
        assert_eq!(lines[0].text, "repeated chorus line");
        assert_eq!(lines[1].timestamp, Duration::from_secs(20));
        assert_eq!(lines[1].text, "repeated chorus line");
    }

    #[test]
    fn blank_text_after_timestamp_is_kept_as_gap() {
        let input = "[00:10.00]\n[00:15.00] Next line";
        let lines = parse_lrc(input);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "");
        assert_eq!(lines[1].text, "Next line");
    }

    #[test]
    fn handles_crlf_line_endings() {
        let input = "[00:19.16] line one\r\n[00:24.09] line two\r\n";
        let lines = parse_lrc(input);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "line one");
        assert_eq!(lines[1].text, "line two");
    }

    #[test]
    fn sorts_output_by_timestamp_even_if_input_is_out_of_order() {
        let input = "[00:30.00] later line\n[00:05.00] earlier line";
        let lines = parse_lrc(input);
        assert_eq!(lines[0].text, "earlier line");
        assert_eq!(lines[1].text, "later line");
    }

    #[test]
    fn accepts_two_or_three_digit_fractional_seconds_as_equal_duration() {
        let two_digit = parse_lrc("[00:19.16] a");
        let three_digit = parse_lrc("[00:19.160] a");
        assert_eq!(two_digit[0].timestamp, three_digit[0].timestamp);
    }
}

#[cfg(test)]
mod enhanced_lrc_tests {
    use super::*;

    fn texts(line: &LyricLine) -> Vec<&str> {
        line.words.iter().map(|w| w.text.as_str()).collect()
    }

    #[test]
    fn word_tags_become_words_and_leave_the_text() {
        let lines =
            parse_lrc("[00:10.00] <00:10.00> Hello <00:10.50> world <00:11.20>\n[00:12.00]plain");
        assert_eq!(lines[0].text, "Hello world");
        assert_eq!(texts(&lines[0]), ["Hello ", "world"]);
        assert_eq!(lines[0].words[0].end, 10.5);
        assert_eq!(lines[0].words[1].end, 11.2);
        assert!(lines[1].words.is_empty());
    }

    #[test]
    fn untagged_lead_in_and_missing_end_tag_are_covered() {
        let lines = parse_lrc("[00:10.00]one <00:10.50>two\n[00:11.00]next");
        assert_eq!(texts(&lines[0]), ["one ", "two"]);
        assert_eq!(lines[0].words[0].start, 10.0);
        assert_eq!(lines[0].words[1].end, 11.0);
    }

    #[test]
    fn cjk_overlaps_and_zero_length_words_stay_ordered() {
        let lines = parse_lrc("[00:01.00]<00:02.00>夜<00:01.50>に<00:01.50>駆ける<00:03.00>");
        assert_eq!(lines[0].text, "夜に駆ける");
        let w = &lines[0].words;
        assert!(
            w.windows(2)
                .all(|p| p[0].start <= p[1].start && p[0].end <= p[1].start)
        );
        assert!(w.iter().all(|w| w.end >= w.start));
    }

    #[test]
    fn repeated_chorus_shifts_word_times() {
        let lines = parse_lrc("[00:10.00][00:20.00]<00:10.00>la <00:10.50>la<00:11.00>");
        assert_eq!(lines[1].words[1].start, 20.5);
        assert_eq!(lines[1].words[1].end, 21.0);
    }

    #[test]
    fn angle_brackets_that_are_not_timestamps_are_text() {
        let lines = parse_lrc("[00:01.00]a <3 b <oh> <00:\n[00:02.00]<00:02.00><00:03.00>");
        assert_eq!(lines[0].text, "a <3 b <oh> <00:");
        assert!(lines[0].words.is_empty());
        assert_eq!(lines[1].text, "");
        assert!(lines[1].words.is_empty());
    }
}
