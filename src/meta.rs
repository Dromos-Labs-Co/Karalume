//! Genre and fallback cover art from the public iTunes Search API (no key).
//! The genre drives the automatic font mood; the cover is used when the
//! player itself doesn't share album art.

use std::time::Duration;

use serde::Deserialize;

use crate::lyrics::{candidates, normalize};
use crate::media::Track;

#[derive(Default)]
pub struct Meta {
    pub genre: Option<String>,
    pub art: Option<Vec<u8>>,
}

#[derive(Deserialize)]
struct Response {
    results: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    track_name: Option<String>,
    artist_name: Option<String>,
    primary_genre_name: Option<String>,
    artwork_url100: Option<String>,
}

pub fn fetch(track: &Track) -> Meta {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let Some((artist, title)) = candidates(track).into_iter().next() else {
        return Meta::default();
    };
    let term = format!("{artist} {title}");
    let url = format!(
        "https://itunes.apple.com/search?term={}&entity=song&limit=10",
        urlencoding::encode(term.trim())
    );
    let Ok(mut resp) = agent.get(&url).call() else { return Meta::default() };
    let Ok(data) = resp.body_mut().read_json::<Response>() else { return Meta::default() };

    let (want_t, want_a) = (normalize(&title), normalize(&artist));
    let score = |i: &Item| {
        let t = normalize(i.track_name.as_deref().unwrap_or(""));
        let a = normalize(i.artist_name.as_deref().unwrap_or(""));
        let mut s = 0;
        if !t.is_empty() && (t.contains(&want_t) || want_t.contains(&t)) {
            s += 2;
        }
        if !a.is_empty() && !want_a.is_empty() && (a.contains(&want_a) || want_a.contains(&a)) {
            s += 3;
        }
        s
    };
    let Some(best) = data.results.iter().max_by_key(|i| score(i)).filter(|i| score(i) >= 3) else {
        return Meta::default();
    };

    let art = best.artwork_url100.as_ref().and_then(|u| {
        let big = u.replace("100x100bb", "600x600bb");
        let mut r = agent.get(&big).call().ok()?;
        r.body_mut().with_config().limit(8 * 1024 * 1024).read_to_vec().ok()
    });
    Meta { genre: best.primary_genre_name.clone(), art }
}
