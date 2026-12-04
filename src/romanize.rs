//! Pronunciation subtitles for lyrics in non-Latin scripts.
//!
//! - Japanese: morphological analysis (Lindera + IPADIC) gives each word's
//!   real reading, including conjugations and particles (は → "wa").
//! - Chinese: Hanyu Pinyin with tone marks.
//! - Everything else (Korean, Cyrillic, Greek, Arabic, Thai, Devanagari…):
//!   standard transliteration via `any_ascii`.

use std::borrow::Cow;
use std::sync::OnceLock;

use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;
use pinyin::ToPinyin;
use wana_kana::ConvertJapanese;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Lang {
    Japanese,
    Chinese,
    Korean,
    Other,
}

/// Romanizes every line that is mostly written in a non-Latin script.
/// The language is decided for the whole song, so kanji in a Japanese song
/// aren't read as Chinese.
pub fn lines<S: AsRef<str>>(lines: &[S]) -> Vec<Option<String>> {
    let has = |f: fn(char) -> bool| lines.iter().any(|l| l.as_ref().chars().any(f));
    let lang = if has(is_kana) {
        Lang::Japanese
    } else if has(is_han) {
        Lang::Chinese
    } else if has(is_hangul) {
        Lang::Korean
    } else {
        Lang::Other
    };
    lines.iter().map(|l| line(l.as_ref(), lang)).collect()
}

fn line(text: &str, lang: Lang) -> Option<String> {
    if !needs_romanization(text) {
        return None;
    }
    let out = match lang {
        Lang::Japanese => japanese(text).unwrap_or_else(|| any_ascii::any_ascii(text)),
        Lang::Chinese => chinese(text),
        Lang::Korean => korean(text),
        Lang::Other => any_ascii::any_ascii(text),
    };
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    (!out.is_empty() && out != text).then_some(out)
}

fn needs_romanization(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let foreign = text.chars().filter(|c| c.is_alphabetic() && !is_latin(*c)).count();
    foreign > 0 && foreign * 3 >= letters
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '\u{00C0}'..='\u{024F}' | '\u{1E00}'..='\u{1EFF}')
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}')
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7A3}')
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}')
}

// ---------------------------------------------------------------- Japanese

fn segmenter() -> Option<&'static Segmenter> {
    static SEG: OnceLock<Option<Segmenter>> = OnceLock::new();
    SEG.get_or_init(|| {
        load_dictionary("embedded://ipadic")
            .ok()
            .map(|d| Segmenter::new(Mode::Normal, d, None))
    })
    .as_ref()
}

/// Common words whose reading the dictionary gets wrong in isolation
/// (二人 is "futari", not "ninin"). Replaced with kana before analysis.
const IRREGULAR: [(&str, &str); 12] = [
    ("二人", "ふたり"),
    ("一人", "ひとり"),
    ("大人", "おとな"),
    ("今日", "きょう"),
    ("明日", "あした"),
    ("昨日", "きのう"),
    ("今年", "ことし"),
    ("上手", "じょうず"),
    ("下手", "へた"),
    ("貴方", "あなた"),
    ("何処", "どこ"),
    ("眼鏡", "めがね"),
];

fn japanese(text: &str) -> Option<String> {
    let seg = segmenter()?;
    let mut text = text.to_string();
    for (kanji, kana) in IRREGULAR {
        text = text.replace(kanji, kana);
    }
    let mut tokens = seg.segment(Cow::Borrowed(&text)).ok()?;
    let mut out = String::new();
    // A word ending in っ doubles the first consonant of the next one: 行っ+た → itta.
    let mut sokuon = false;
    let mut prev_pos = String::new();
    for t in tokens.iter_mut() {
        let surface = t.surface.to_string();
        if surface.trim().is_empty() {
            continue;
        }
        let d: Vec<String> = t.details().into_iter().map(str::to_string).collect();
        let field = |i: usize| d.get(i).map(String::as_str).filter(|s| *s != "*" && !s.is_empty());
        let (pos1, pos2) = (field(0).unwrap_or(""), field(1).unwrap_or(""));

        if pos1 == "記号" || surface.chars().all(|c| !c.is_alphanumeric()) {
            out.push_str(&punctuation(&surface));
            continue;
        }

        // Particles は/へ are pronounced "wa"/"e"; otherwise use the reading.
        let reading = if pos1 == "助詞" && (surface == "は" || surface == "へ") {
            field(8).or(field(7)).unwrap_or(&surface).to_string()
        } else {
            field(7).unwrap_or(&surface).to_string()
        };
        let ends_sokuon = reading.ends_with(['っ', 'ッ']);
        let mut roman = if reading.chars().any(is_kana) {
            kana_to_romaji(&reading)
        } else if reading.chars().any(|c| c.is_alphabetic() && !is_latin(c)) {
            any_ascii::any_ascii(&reading).to_lowercase()
        } else {
            reading
        };
        if std::mem::replace(&mut sokuon, ends_sokuon)
            && let Some(c) = roman.chars().next().filter(|c| c.is_ascii_alphabetic() && !"aeiou".contains(*c)) {
                roman.insert(0, if roman.starts_with("ch") { 't' } else { c });
            }

        // Glue auxiliaries and suffixes to their word: 食べ+た → "tabeta".
        // Auxiliaries conjugate verbs/adjectives (食べ+た); after a noun or
        // particle they're their own word (だけ だった).
        let conjugates = matches!(prev_pos.as_str(), "動詞" | "形容詞" | "助動詞");
        let attach = (pos1 == "助動詞" && conjugates)
            || (pos1 == "動詞" && pos2 == "非自立")
            || pos2 == "接尾"
            || (pos1 == "助詞" && pos2 == "接続助詞" && matches!(surface.as_str(), "て" | "で" | "ば"));
        if !out.is_empty() && !attach && !out.ends_with(['"', '(', ' ']) {
            out.push(' ');
        }
        out.push_str(&roman);
        prev_pos = pos1.to_string();
    }
    Some(out)
}

fn punctuation(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '、' | '，' => ",".to_string(),
            '。' | '．' => ".".to_string(),
            '！' => "!".to_string(),
            '？' => "?".to_string(),
            '「' | '『' => " \"".to_string(),
            '」' | '』' => "\" ".to_string(),
            '（' => " (".to_string(),
            '）' => ")".to_string(),
            '・' | '　' => " ".to_string(),
            '〜' | '～' => "~".to_string(),
            '…' => "…".to_string(),
            c if c.is_ascii() => c.to_string(),
            c => any_ascii::any_ascii(&c.to_string()),
        })
        .collect()
}

const FOREIGN_KANA: [(&str, &str); 22] = [
    ("ファ", "fa"), ("フィ", "fi"), ("フェ", "fe"), ("フォ", "fo"),
    ("ティ", "ti"), ("ディ", "di"), ("トゥ", "tu"), ("ドゥ", "du"),
    ("ウィ", "wi"), ("ウェ", "we"), ("ウォ", "wo"),
    ("ヴァ", "va"), ("ヴィ", "vi"), ("ヴェ", "ve"), ("ヴォ", "vo"), ("ヴ", "vu"),
    ("シェ", "she"), ("ジェ", "je"), ("チェ", "che"), ("ツァ", "tsa"), ("イェ", "ye"), ("デュ", "dyu"),
];

/// Hepburn-style romaji. Long-vowel marks repeat the vowel (トーキョー → tookyoo).
fn kana_to_romaji(kana: &str) -> String {
    let mut out = String::new();
    for (i, chunk) in kana.split('ー').enumerate() {
        if i > 0
            && let Some(v) = out.chars().rev().find(|c| "aeiou".contains(*c)) {
                out.push(v);
            }
        // Katakana for foreign sounds that the converter doesn't know.
        let mut chunk = chunk.to_string();
        for (k, r) in FOREIGN_KANA {
            chunk = chunk.replace(k, r);
        }
        out.push_str(&chunk.as_str().to_romaji());
    }
    // A trailing small っ is a cut-off sound with nothing to double.
    let out = out.to_lowercase();
    out.trim_end_matches(['っ', 'ッ']).to_string()
}

// ---------------------------------------------------------------- Korean

/// Revised Romanization of Korean, with the most common sound-linking rules.
fn korean(text: &str) -> String {
    const INITIAL: [&str; 19] =
        ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
    const VOWEL: [&str; 21] = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu",
        "eu", "ui", "i",
    ];
    // Final consonant when it ends a syllable, and what it sounds like when it
    // moves onto a following vowel (e.g. 사람이 → sarami).
    const FINAL: [(&str, &str); 28] = [
        ("", ""), ("k", "g"), ("k", "kk"), ("k", "ks"), ("n", "n"), ("n", "nj"), ("n", "n"), ("t", "d"),
        ("l", "r"), ("k", "lg"), ("m", "lm"), ("l", "lb"), ("l", "ls"), ("l", "lt"), ("p", "lp"), ("l", "r"),
        ("m", "m"), ("p", "b"), ("p", "ps"), ("t", "s"), ("t", "ss"), ("ng", "ng"), ("t", "j"), ("t", "ch"),
        ("k", "k"), ("t", "t"), ("p", "p"), ("t", ""),
    ];
    let syll = |c: char| -> Option<(usize, usize, usize)> {
        let s = (c as u32).checked_sub(0xAC00)?;
        (s < 11172).then_some(((s / 588) as usize, ((s % 588) / 28) as usize, (s % 28) as usize))
    };
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut carried: Option<&str> = None;
    for (i, &c) in chars.iter().enumerate() {
        let Some((l, v, t)) = syll(c) else {
            out.push_str(&any_ascii::any_ascii(&c.to_string()));
            carried = None;
            continue;
        };
        match carried.take() {
            Some(init) => out.push_str(init),
            None => out.push_str(INITIAL[l]),
        }
        out.push_str(VOWEL[v]);
        let next = chars.get(i + 1).and_then(|n| syll(*n));
        match next {
            // Next syllable starts with a silent ㅇ: the final consonant links over.
            Some((11, _, _)) if t != 0 && t != 21 => carried = Some(FINAL[t].1),
            // ㄹ+ㄹ and ㄴ+ㄹ are both pronounced "ll".
            Some((5, _, _)) if t == 8 || t == 4 => {
                out.push('l');
                carried = Some("l");
            }
            _ => out.push_str(FINAL[t].0),
        }
    }
    out
}

// ---------------------------------------------------------------- Chinese

fn chinese(text: &str) -> String {
    let mut out = String::new();
    let mut last_was_syllable = false;
    for c in text.chars() {
        if let Some(p) = c.to_pinyin() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(p.with_tone());
            last_was_syllable = true;
        } else {
            let s = if c.is_ascii() { c.to_string() } else { punctuation(&c.to_string()) };
            if last_was_syllable && c.is_alphanumeric() {
                out.push(' ');
            }
            out.push_str(&s);
            last_was_syllable = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &str) -> String {
        lines(&[s])[0].clone().unwrap_or_default()
    }

    #[test]
    fn japanese_sentence() {
        assert_eq!(one("君が好き"), "kimi ga suki");
        assert_eq!(one("私は東京へ行った"), "watashi wa toukyou e itta");
        assert_eq!(one("二人だけの空"), "futari dake no sora");
        assert_eq!(one("「さよなら」だけだった"), "\"sayonara\" dake datta");
        assert_eq!(one("フェンス越しに"), "fensugoshi ni");
    }

    #[test]
    fn japanese_conjugation_and_katakana() {
        assert_eq!(one("食べた"), "tabeta");
        assert_eq!(one("コーヒー"), "koohii");
        assert_eq!(one("あっ"), "a");
    }

    #[test]
    fn chinese_pinyin() {
        assert_eq!(one("我爱你"), "wǒ ài nǐ");
    }

    #[test]
    fn korean_and_cyrillic() {
        assert_eq!(one("사랑해"), "saranghae");
        assert_eq!(one("좋아 사람이"), "joa sarami");
        assert_eq!(one("신라"), "silla");
        assert_eq!(one("Привет"), "Privet");
    }

    #[test]
    fn latin_lines_untouched() {
        assert_eq!(lines(&["Hello world", "Canción de amor"]), vec![None, None]);
    }

    #[test]
    fn whole_song_decides_language() {
        // Kanji-only line in a song that also has kana → Japanese reading.
        let r = lines(&["夢", "君がいる"]);
        assert_eq!(r[0].as_deref(), Some("yume"));
    }
}

#[cfg(test)]
mod samples {
    #[test]
    #[ignore = "prints sample output for manual review"]
    fn print_samples() {
        let jp = ["沈むように溶けてゆくように", "二人だけの空が広がる夜に", "さよならだけだった", "騒がしい日々に笑えない君に", "思い付く限り眩しい明日を"];
        for (l, r) in jp.iter().zip(super::lines(&jp)) {
            println!("{l}\n  {}", r.unwrap_or_default());
        }
        let ko = ["너의 이름을 불러", "봄날 같은 너를 기억해", "우린 함께 있을 거야"];
        for (l, r) in ko.iter().zip(super::lines(&ko)) {
            println!("{l}\n  {}", r.unwrap_or_default());
        }
        let zh = ["月亮代表我的心", "你问我爱你有多深"];
        for (l, r) in zh.iter().zip(super::lines(&zh)) {
            println!("{l}\n  {}", r.unwrap_or_default());
        }
        let ru = ["Я люблю тебя", "Ой, то не вечер"];
        for (l, r) in ru.iter().zip(super::lines(&ru)) {
            println!("{l}\n  {}", r.unwrap_or_default());
        }
    }
}
