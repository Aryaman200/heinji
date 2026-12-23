//! Free, keyless sources: Wikipedia for general knowledge, Europe PMC for papers.

use futures_util::future::join_all;
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashSet, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(8);
const EXCERPT: usize = 2400;

#[derive(Serialize, Clone)]
pub struct Source {
    pub title: String,
    pub url: String,
    pub site: String,
    pub text: String,
}

/// A source that didn't answer, as opposed to one with nothing to offer.
pub struct Busy;

/// Returns what was found, and whether any source failed to answer.
pub async fn search(http: &reqwest::Client, question: &str, wiki: &[String], papers: &[String]) -> (Vec<Source>, bool) {
    let (wiki, papers) = tokio::join!(
        join_all(wiki.iter().map(|q| wikipedia(http, q, question))),
        join_all(papers.iter().map(|q| europe_pmc(http, q))),
    );
    let (mut seen, mut sources, mut failed) = (HashSet::new(), Vec::new(), false);
    for result in wiki.into_iter().chain(papers) {
        match result {
            Ok(found) => sources.extend(found.into_iter().filter(|s| !s.text.is_empty() && seen.insert(s.url.clone()))),
            Err(Busy) => failed = true,
        }
    }
    (sources, failed)
}

async fn get(http: &reqwest::Client, url: &str, query: &[(&str, &str)]) -> Result<Value, Busy> {
    let res = http.get(url).query(query).timeout(TIMEOUT).send().await;
    let res = res.and_then(|r| r.error_for_status()).map_err(|_| Busy)?;
    res.json().await.map_err(|_| Busy)
}

/// One request per query: finds articles and returns their text together.
async fn wikipedia(http: &reqwest::Client, q: &str, question: &str) -> Result<Vec<Source>, Busy> {
    let found = get(http, "https://en.wikipedia.org/w/api.php", &[
        ("action", "query"), ("format", "json"), ("formatversion", "2"),
        ("generator", "search"), ("gsrlimit", "3"), ("gsrsearch", q),
        ("prop", "revisions|info"), ("rvprop", "content"), ("rvslots", "main"), ("inprop", "url"),
    ])
    .await?;
    let mut pages: Vec<&Value> = found["query"]["pages"].as_array().into_iter().flatten().collect();
    pages.sort_by_key(|p| p["index"].as_i64());
    let query = format!("{q} {question}");
    Ok(pages
        .into_iter()
        .filter_map(|page| {
            let wikitext = page["revisions"][0]["slots"]["main"]["content"].as_str()?;
            Some(Source {
                title: page["title"].as_str()?.into(),
                url: page["fullurl"].as_str()?.into(),
                site: "Wikipedia".into(),
                text: excerpt(&plain(wikitext), &query),
            })
        })
        .collect())
}

/// Reduces wikitext to readable prose: drops templates, tables, references and
/// files, and keeps the label of each link.
fn plain(wikitext: &str) -> String {
    let mut out = String::with_capacity(wikitext.len() / 2);
    let mut rest = wikitext;
    let mut depth = 0usize; // inside {{templates}} and {|tables|}
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{") || rest.starts_with("{|") {
            depth += 1;
            rest = &rest[2..];
        } else if depth > 0 && (rest.starts_with("}}") || rest.starts_with("|}")) {
            // "|}}" closes a template whose last field is empty.
            rest = &rest[if rest.starts_with("|}}") { 3 } else { 2 }..];
            depth -= 1;
        } else if depth > 0 {
            rest = &rest[c.len_utf8()..];
        } else if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |i| &rest[i + 3..]);
        } else if rest.starts_with("<ref") && !rest.starts_with("<references") {
            let open_end = rest.find('>').unwrap_or(rest.len() - 1);
            rest = if rest[..open_end].ends_with('/') {
                &rest[open_end + 1..]
            } else {
                rest.find("</ref>").map_or("", |i| &rest[i + 6..])
            };
        } else if rest.starts_with("[[") {
            let Some(end) = link_end(rest) else { break };
            let inner = &rest[2..end - 2];
            let lower = inner.to_lowercase();
            if !["file:", "image:", "category:"].iter().any(|p| lower.starts_with(p)) {
                out.push_str(inner.rsplit('|').next().unwrap_or(inner));
            }
            rest = &rest[end..];
        } else if rest.starts_with("''") {
            rest = rest.trim_start_matches('\'');
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    strip_tags(&out).replace("&nbsp;", " ").replace("&ndash;", "–")
}

/// Where the link at the start of `s` closes, allowing for links nested in captions.
fn link_end(s: &str) -> Option<usize> {
    let (bytes, mut depth, mut i) = (s.as_bytes(), 0, 0);
    while i + 1 < bytes.len() {
        match &bytes[i..i + 2] {
            b"[[" => depth += 1,
            b"]]" => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 2);
                }
            }
            _ => {
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    None
}

async fn europe_pmc(http: &reqwest::Client, q: &str) -> Result<Vec<Source>, Busy> {
    let found = get(http, "https://www.ebi.ac.uk/europepmc/webservices/rest/search", &[
        ("format", "json"), ("resultType", "core"), ("pageSize", "3"), ("query", q),
    ])
    .await?;
    Ok(found["resultList"]["result"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let journal = r["journalInfo"]["journal"]["title"].as_str().unwrap_or("Europe PMC");
            let year = r["pubYear"].as_str().unwrap_or("");
            Some(Source {
                title: strip_tags(r["title"].as_str()?).trim_end_matches('.').into(),
                url: format!("https://europepmc.org/article/{}/{}", r["source"].as_str()?, r["id"].as_str()?),
                site: format!("{journal} {year}").trim().into(),
                text: strip_tags(r["abstractText"].as_str()?).chars().take(EXCERPT).collect(),
            })
        })
        .collect())
}

/// The opening paragraph plus the paragraphs that best match the query.
/// Words that are rare in the article count for more.
fn excerpt(article: &str, query: &str) -> String {
    let words: HashSet<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 3)
        .map(String::from)
        .collect();
    let paras: Vec<&str> = article
        .lines()
        .map(str::trim)
        .filter(|p| p.len() > 60 && !p.starts_with("=="))
        .collect();
    let lower: Vec<String> = paras.iter().map(|p| p.to_lowercase()).collect();
    let mut scores = vec![0u64; paras.len()];
    for w in &words {
        let hits: Vec<usize> = (0..lower.len()).filter(|&i| lower[i].contains(w.as_str())).collect();
        for &i in &hits {
            scores[i] += (1000.0 * (1.0 + lower.len() as f64 / hits.len() as f64).ln()) as u64;
        }
    }
    let mut order: Vec<usize> = (1..paras.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(scores[i]));
    let (mut chosen, mut size) = (Vec::new(), 0);
    for i in (0..paras.len().min(1)).chain(order) {
        chosen.push(i);
        size += paras[i].len();
        if size >= EXCERPT {
            break;
        }
    }
    chosen.sort_unstable();
    let text: Vec<String> = chosen.iter().map(|&i| paras[i].chars().take(EXCERPT).collect()).collect();
    text.join("\n")
}

fn strip_tags(html: &str) -> String {
    let mut inside = false;
    html.chars()
        .filter(|&c| {
            match c {
                '<' => inside = true,
                '>' if inside => {
                    inside = false;
                    return false;
                }
                _ => {}
            }
            !inside
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpt_keeps_opening_and_relevant_paragraphs() {
        let filler = "Nothing much to see in this paragraph at all, just padding. ".repeat(30);
        let hit = "Astronauts report that visibility from orbit depends on the light and weather conditions.";
        let opening = "The Great Wall of China is a series of fortifications in northern China, built over centuries.";
        let article = format!("{opening}\n== History ==\n{filler}\n{filler}\n{hit}");
        let e = excerpt(&article, "wall visibility orbit");
        assert!(e.starts_with(opening) && e.contains(hit) && !e.contains("=="));
        assert_eq!(excerpt("", "x"), "");
    }

    #[test]
    fn wikitext_becomes_prose() {
        let w = "{{Infobox|a={{b|}}|c}}[[File:x.jpg|thumb|A [[wall]]]]The '''Great [[wall|Wall]]'''<ref name=\"a\" /> is<ref>{{cite}}</ref> [[long]]&nbsp;“indeed”.<!-- x -->{| t\n|-\n|}";
        assert_eq!(plain(w), "The Great Wall is long “indeed”.");
        assert_eq!(plain("[[broken"), "");
        assert_eq!(plain("a<ref"), "a");
    }

    #[test]
    fn tags_are_removed() {
        assert_eq!(strip_tags("<h4>Aim</h4>H<sub>2</sub>O"), "AimH2O");
    }
}
