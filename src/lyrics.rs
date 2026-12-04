//! Lyrics lookup (LRCLIB, free, no API key) and LRC parsing, with a disk cache.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::media::Track;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Lyrics {
    Synced(Vec<LyricLine>),
    Plain(Vec<String>),
    Instrumental,
    NotFound,
}

// ---------------------------------------------------------------- LRC parsing

/// Parses `[mm:ss.xx]text` lines. Supports several timestamps per line and the
/// `[offset:±ms]` tag. Empty lines are kept as instrumental breaks.
pub fn parse_lrc(src: &str) -> Vec<LyricLine> {
    let mut offset: i64 = 0;
    let mut out = Vec::new();
    for raw in src.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            let tag = &stripped[..end];
            if let Some(v) = tag.strip_prefix("offset:") {
                offset = v.trim().parse().unwrap_or(0);
            } else if let Some(ms) = parse_stamp(tag) {
                stamps.push(ms);
            }
            rest = stripped[end + 1..].trim_start();
        }
        for ms in stamps {
            // A positive LRC offset means lyrics should appear earlier.
            let t = (ms as i64 - offset).max(0) as u64;
            out.push(LyricLine { time_ms: t, text: rest.trim().to_string() });
        }
    }
    out.sort_by_key(|l| l.time_ms);
    // Collapse runs of empty lines.
    out.dedup_by(|b, a| a.text.is_empty() && b.text.is_empty());
    out
}

fn parse_stamp(tag: &str) -> Option<u64> {
    let (m, s) = tag.split_once(':')?;
    let m: u64 = m.trim().parse().ok()?;
    let (sec, frac) = match s.split_once(['.', ':']) {
        Some((a, b)) => (a, b),
        None => (s, "0"),
    };
    let sec: u64 = sec.trim().parse().ok()?;
    let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
    let frac_ms = match digits.len() {
        0 => 0,
        1 => digits.parse::<u64>().ok()? * 100,
        2 => digits.parse::<u64>().ok()? * 10,
        _ => digits[..3].parse::<u64>().ok()?,
    };
    Some(m * 60_000 + sec * 1000 + frac_ms)
}

// ---------------------------------------------------------------- fetching

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct LrcLibTrack {
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    instrumental: Option<bool>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

/// Finds lyrics for a track: disk cache first, then LRCLIB.
pub fn fetch(track: &Track) -> Result<Lyrics, String> {
    let cache = cache_path(track);
    if let Some(path) = &cache
        && let Ok(text) = std::fs::read_to_string(path)
            && let Ok(l) = serde_json::from_str::<Lyrics>(&text) {
                return Ok(l);
            }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .user_agent(concat!("Karalume/", env!("CARGO_PKG_VERSION"), " (desktop lyrics app)"))
        .build()
        .into();

    let mut results: Vec<LrcLibTrack> = Vec::new();
    let mut last_err = None;
    for (artist, title) in candidates(track) {
        let mut url = format!(
            "https://lrclib.net/api/search?track_name={}",
            urlencoding::encode(&title)
        );
        if !artist.is_empty() {
            url.push_str("&artist_name=");
            url.push_str(&urlencoding::encode(&artist));
        }
        match search(&agent, &url) {
            Ok(r) => {
                let good = r.iter().any(|t| t.synced_lyrics.is_some());
                results.extend(r);
                if good {
                    break;
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    if results.iter().all(|t| t.synced_lyrics.is_none()) {
        // Last resort: free-text search.
        let q = format!("{} {}", clean_artist(&track.artist), clean_title(&track.title));
        let url = format!("https://lrclib.net/api/search?q={}", urlencoding::encode(q.trim()));
        match search(&agent, &url) {
            Ok(r) => results.extend(r),
            Err(e) => last_err = Some(e),
        }
    }

    if results.is_empty() {
        if let Some(e) = last_err {
            return Err(e);
        }
        return Ok(Lyrics::NotFound);
    }

    let lyrics = pick_best(track, results);
    if let (Some(path), Lyrics::Synced(_) | Lyrics::Plain(_) | Lyrics::Instrumental) =
        (&cache, &lyrics)
    {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string(&lyrics) {
            let _ = std::fs::write(path, json);
        }
    }
    Ok(lyrics)
}

fn search(agent: &ureq::Agent, url: &str) -> Result<Vec<LrcLibTrack>, String> {
    let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
    resp.body_mut()
        .read_json::<Vec<LrcLibTrack>>()
        .map_err(|e| e.to_string())
}

fn pick_best(track: &Track, results: Vec<LrcLibTrack>) -> Lyrics {
    let want_title = normalize(&clean_title(&track.title));
    let want_dur = track.duration_ms as f64 / 1000.0;

    let score = |t: &LrcLibTrack| -> f64 {
        let mut s = 0.0;
        if t.synced_lyrics.is_none() {
            s += 1000.0;
        }
        if t.synced_lyrics.is_none() && t.plain_lyrics.is_none() && t.instrumental != Some(true) {
            s += 5000.0;
        }
        if want_dur > 0.0
            && let Some(d) = t.duration {
                let diff = (d - want_dur).abs();
                s += diff * 10.0 + if diff > 12.0 { 400.0 } else { 0.0 };
            }
        let got = normalize(&clean_title(t.track_name.as_deref().unwrap_or("")));
        if !(got.contains(&want_title) || want_title.contains(&got)) {
            s += 300.0;
        }
        if t.artist_name.is_none() {
            s += 50.0;
        }
        s
    };

    let best = results
        .into_iter()
        .min_by(|a, b| score(a).total_cmp(&score(b)));
    let Some(best) = best else { return Lyrics::NotFound };

    if let Some(synced) = best.synced_lyrics.as_deref() {
        let lines = parse_lrc(synced);
        if !lines.is_empty() {
            return Lyrics::Synced(lines);
        }
    }
    if best.instrumental == Some(true) {
        return Lyrics::Instrumental;
    }
    if let Some(plain) = best.plain_lyrics.as_deref() {
        let lines: Vec<String> = plain.lines().map(|l| l.trim().to_string()).collect();
        if lines.iter().any(|l| !l.is_empty()) {
            return Lyrics::Plain(lines);
        }
    }
    Lyrics::NotFound
}

/// (artist, title) pairs to try, most specific first.
pub(crate) fn candidates(track: &Track) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |a: String, t: String| {
        let pair = (a.trim().to_string(), t.trim().to_string());
        if !pair.1.is_empty() && !out.contains(&pair) {
            out.push(pair);
        }
    };

    let artist = clean_artist(&track.artist);
    let title = clean_title(&track.title);

    // Browser videos are usually titled "Artist - Song (Official Video)" and the
    // "artist" is the channel name.
    if let Some((a, t)) = title.split_once(" - ").or_else(|| title.split_once(" – "))
        && (track.is_browser() || artist.is_empty() || normalize(a).contains(&normalize(&artist))) {
            push(a.to_string(), clean_title(t));
        }
    push(artist.clone(), title.clone());
    push(track.artist.clone(), track.title.clone());
    // Only the first credited artist ("A, B & C" → "A").
    if let Some(first) = artist.split([',', '&']).next() {
        push(first.to_string(), title.clone());
    }
    out
}

pub fn clean_title(t: &str) -> String {
    const NOISE: [&str; 14] = [
        "official", "video", "audio", "lyric", "visualizer", "remaster", "feat", "ft.", "with ",
        "mv", "m/v", "hd", "4k", "explicit",
    ];
    let mut s = String::with_capacity(t.len());
    let mut depth = 0usize;
    let mut buf = String::new();
    for c in t.chars() {
        match c {
            '(' | '[' | '【' => {
                if depth == 0 {
                    buf.clear();
                }
                depth += 1;
                buf.push(c);
            }
            ')' | ']' | '】' if depth > 0 => {
                depth -= 1;
                buf.push(c);
                if depth == 0 {
                    let lower = buf.to_lowercase();
                    if !NOISE.iter().any(|n| lower.contains(n)) {
                        s.push_str(&buf);
                    }
                    buf.clear();
                }
            }
            _ if depth > 0 => buf.push(c),
            _ => s.push(c),
        }
    }
    s.push_str(&buf);
    // "Song - Remastered 2011", "Song - 2015 Remaster", "Song - Live at …"
    let mut s = s.trim().to_string();
    if let Some(idx) = s.rfind(" - ") {
        let tail = s[idx + 3..].to_lowercase();
        if ["remaster", "version", "mono", "stereo", "edit", "mix", "live"]
            .iter()
            .any(|k| tail.contains(k))
        {
            s.truncate(idx);
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_artist(a: &str) -> String {
    let a = a.trim();
    let a = a.strip_suffix(" - Topic").unwrap_or(a);
    let a = a.strip_suffix("VEVO").unwrap_or(a);
    a.trim().to_string()
}

pub(crate) fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn cache_path(track: &Track) -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let name: String = format!("{} - {}", track.artist, track.title)
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' })
        .take(120)
        .collect();
    Some(base.join("Karalume").join("cache").join(format!("{}.json", name.trim())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc() {
        let l = parse_lrc("[ar:x]\n[00:01.50]Hello\n[00:03.00][00:10.2]Again\n[00:05.000]\n[00:06.00]\n[00:07.123]End");
        let times: Vec<u64> = l.iter().map(|l| l.time_ms).collect();
        assert_eq!(times, vec![1500, 3000, 5000, 7123, 10200]);
        assert_eq!(l[0].text, "Hello");
        assert_eq!(l[2].text, "");
    }

    #[test]
    fn offset_tag() {
        let l = parse_lrc("[offset:500]\n[00:02.00]A");
        assert_eq!(l[0].time_ms, 1500);
    }

    #[test]
    fn cleans_titles() {
        assert_eq!(clean_title("Song Name (Official Music Video)"), "Song Name");
        assert_eq!(clean_title("Song - Remastered 2011"), "Song");
        assert_eq!(clean_title("Song (feat. Someone) [Lyric Video]"), "Song");
        assert_eq!(clean_title("Love (Part 2)"), "Love (Part 2)");
    }

    #[test]
    fn browser_candidates() {
        let t = Track {
            title: "Daft Punk - Something About Us (Official Video)".into(),
            artist: "Daft Punk".into(),
            album: String::new(),
            duration_ms: 0,
            source: "Chrome".into(),
        };
        let c = candidates(&t);
        assert_eq!(c[0], ("Daft Punk".to_string(), "Something About Us".to_string()));
    }
}
