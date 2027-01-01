//! What a voice says, in lines.

use fernim_core::sound::Spoken;

/// The most letters of a line of subtitles, which players show in two rows.
const LONGEST: usize = 84;

/// Divides `words` in lines, each one during what it takes of the time that is `spoken`.
///
/// If there are as many lines as phrases, each one is a phrase. If not, it is as if each letter took
/// the same time and the silences none. A line ends after a period if
/// it can, or else after another sign, or else between two words.
pub(crate) fn lines(words: &str, spoken: &[(f64, f64)]) -> Vec<Spoken> {
    let texts = divide(words);
    let total: usize = texts.iter().map(|t| t.chars().count()).sum();
    let voice: f64 = spoken.iter().map(|(from, to)| to - from).sum();
    if total == 0 || voice == 0.0 {
        return Vec::new();
    }
    if texts.len() == spoken.len() {
        let each = texts.into_iter().zip(spoken);
        return each
            .map(|(text, &(from, to))| Spoken { from, to, text })
            .collect();
    }
    // the moment at which `part` of what is spoken has been said; at the end of a phrase, or at the
    // start of the next one
    let moment = |part: f64, is_start: bool| {
        let mut left = part * voice;
        for &(from, to) in spoken {
            let length = to - from;
            if left < length - 1e-3 || (!is_start && left <= length + 1e-3) {
                return from + left.min(length);
            }
            left = (left - length).max(0.0);
        }
        spoken.last().map_or(0.0, |last| last.1)
    };
    let mut said = 0;
    let line = |text: String| {
        let from = said as f64 / total as f64;
        said += text.chars().count();
        Spoken {
            from: moment(from, true),
            to: moment(said as f64 / total as f64, false),
            text,
        }
    };
    texts.into_iter().map(line).collect()
}

/// `words` in pieces of up to [`LONGEST`] letters, unless one word is longer.
fn divide(words: &str) -> Vec<String> {
    let mut out = Vec::new();
    // someone who writes lines wants those
    for paragraph in words.lines() {
        let words: Vec<&str> = paragraph.split_whitespace().collect();
        let mut rest = &words[..];
        while !rest.is_empty() {
            let mut length = 0;
            let fits = rest.iter().take_while(|word| {
                length += word.chars().count() + 1;
                length <= LONGEST + 1
            });
            let fits = fits.count().max(1);
            let end = if fits == rest.len() {
                fits
            } else {
                // not so early that the line is almost empty
                let after = |signs: &[char]| {
                    let last = rest[..fits].iter().rposition(|word| word.ends_with(signs));
                    last.map(|i| i + 1).filter(|end| end * 3 >= fits)
                };
                let sentence = after(&['.', '?', '!', '…']);
                sentence.or_else(|| after(&[',', ';', ':'])).unwrap_or(fits)
            };
            out.push(rest[..end].join(" "));
            rest = &rest[end..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_text_is_a_line_as_long_as_the_voice() {
        let lines = lines("  A  circle. ", &[(0.5, 2.0)]);
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].from, lines[0].to), (0.5, 2.0));
        assert_eq!(lines[0].text, "A circle.");
        assert!(super::lines("", &[(0.0, 1.0)]).is_empty());
        assert!(super::lines("something", &[]).is_empty());
    }

    #[test]
    fn lines_end_where_a_sentence_does() {
        let words = "The sum of the first odd numbers is always a square. That can be seen \
                     without a formula, with dots; it is enough to add a corner each time to the \
                     square that was there before";
        let got = divide(words);
        assert_eq!(
            got,
            [
                "The sum of the first odd numbers is always a square.",
                "That can be seen without a formula, with dots;",
                "it is enough to add a corner each time to the square that was there before",
            ]
        );
        assert_eq!(divide("one\n\ntwo"), ["one", "two"]);
        let long = "a".repeat(100);
        assert_eq!(divide(&format!("{long} b")), [long.as_str(), "b"]);
    }

    #[test]
    fn as_many_lines_as_phrases() {
        let got = lines("One.\nA much longer one.", &[(0.0, 2.0), (2.5, 3.0)]);
        let times: Vec<_> = got.iter().map(|c| (c.from, c.to)).collect();
        assert_eq!(times, [(0.0, 2.0), (2.5, 3.0)]);
    }

    /// Two sentences with a silence between them: each one stays on its side.
    #[test]
    fn silences_are_not_said() {
        let spoken = [(0.0, 2.0), (3.0, 5.0)];
        let got = lines("one two\nsix ten", &spoken);
        let times: Vec<_> = got.iter().map(|c| (c.from, c.to)).collect();
        assert_eq!(times, [(0.0, 2.0), (3.0, 5.0)]);
        let got = lines("ab\ncd\nef\ngh", &spoken);
        let times: Vec<_> = got.iter().map(|c| (c.from, c.to)).collect();
        assert_eq!(times, [(0.0, 1.0), (1.0, 2.0), (3.0, 4.0), (4.0, 5.0)]);
    }
}
