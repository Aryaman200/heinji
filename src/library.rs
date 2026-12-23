//! Free sources that need no key. Each one is either edited, peer reviewed or official,
//! and anything weaker, such as a preprint, is labelled.

use futures_util::{FutureExt, future::join_all};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(8);
const EXCERPT: usize = 2400;

/// What to look up, and where. Gemini fills this in for each question.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Plan {
    pub wikipedia: Vec<String>,
    pub papers: Vec<String>,
    pub journals: Vec<String>,
    pub education: Vec<String>,
    pub health: Vec<String>,
    /// World Bank series as COUNTRY/INDICATOR, such as IND/SP.DYN.LE00.IN.
    pub statistics: Vec<String>,
}

impl Plan {
    /// Drops blanks and keeps the number of requests small.
    pub fn trim(&mut self) {
        for (list, max) in [
            (&mut self.wikipedia, 2), (&mut self.papers, 2), (&mut self.journals, 1),
            (&mut self.education, 1), (&mut self.health, 1), (&mut self.statistics, 3),
        ] {
            list.retain(|q| !q.trim().is_empty());
            list.truncate(max);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.topics().is_empty() && self.statistics.is_empty()
    }

    /// The searches in words, for showing progress.
    pub fn topics(&self) -> Vec<&str> {
        let mut all: Vec<&str> = Vec::new();
        for q in [&self.wikipedia, &self.papers, &self.journals, &self.education, &self.health].into_iter().flatten() {
            if !all.iter().any(|a| a.eq_ignore_ascii_case(q)) {
                all.push(q);
            }
        }
        all
    }
}

#[derive(Serialize, Clone)]
pub struct Source {
    pub title: String,
    pub url: String,
    pub site: String,
    /// encyclopedia, journal, preprint, health, education or statistics.
    pub kind: &'static str,
    /// Something the reader should know, such as "Systematic review".
    pub note: &'static str,
    /// The service that supplied it.
    pub provider: &'static str,
    pub text: String,
}

/// A source that didn't answer, as opposed to one with nothing to offer.
pub struct Busy;

/// Returns what was found, and whether any source failed to answer.
pub async fn search(http: &reqwest::Client, question: &str, plan: &Plan) -> (Vec<Source>, bool) {
    let mut jobs = Vec::new();
    jobs.extend(plan.statistics.iter().map(|q| world_bank(http, q).boxed()));
    jobs.extend(plan.health.iter().map(|q| medline_plus(http, q).boxed()));
    jobs.extend(plan.papers.iter().map(|q| europe_pmc(http, q).boxed()));
    jobs.extend(plan.journals.iter().map(|q| doaj(http, q).boxed()));
    jobs.extend(plan.education.iter().map(|q| eric(http, q).boxed()));
    jobs.extend(plan.wikipedia.iter().map(|q| wikipedia(http, q, question).boxed()));

    let (mut seen, mut sources, mut failed) = (HashSet::new(), Vec::<Source>::new(), false);
    for result in join_all(jobs).await {
        match result {
            // The same paper can come from two services, so compare titles too.
            Ok(found) => sources.extend(found.into_iter().filter(|s| {
                !s.text.is_empty() && seen.insert(s.url.clone()) && seen.insert(format!("{} {}", s.provider == "Wikipedia", s.title.to_lowercase()))
            })),
            Err(Busy) => failed = true,
        }
    }
    (sources, failed)
}

async fn fetch(http: &reqwest::Client, url: &str, query: &[(&str, &str)]) -> Result<reqwest::Response, Busy> {
    let res = http.get(url).query(query).timeout(TIMEOUT).send().await;
    res.and_then(|r| r.error_for_status()).map_err(|_| Busy)
}

async fn get(http: &reqwest::Client, url: &str, query: &[(&str, &str)]) -> Result<Value, Busy> {
    fetch(http, url, query).await?.json().await.map_err(|_| Busy)
}

/// Letters, numbers and spaces only, so a query can't be read as search syntax.
fn words(q: &str) -> String {
    let clean: String = q.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Search services rank loosely, so keep only papers that mention most of the query's words.
fn on_topic(query: &str, s: &Source) -> bool {
    let text = format!("{} {}", s.title, s.text).to_lowercase();
    let query = query.to_lowercase();
    // Compare the start of each word, so "vaccine" matches "vaccination".
    let stems: Vec<String> = words(&query).split(' ').filter(|w| w.chars().count() > 3).map(|w| w.chars().take(6).collect()).collect();
    let hits = stems.iter().filter(|w| text.contains(w.as_str())).count();
    hits * 4 >= stems.len() * 3
}

fn abstract_of(text: &str) -> String {
    strip_tags(&unescape(text)).chars().take(EXCERPT).collect()
}

/// One request per query: finds articles and returns their text together.
async fn wikipedia(http: &reqwest::Client, q: &str, question: &str) -> Result<Vec<Source>, Busy> {
    let found = get(http, "https://en.wikipedia.org/w/api.php", &[
        ("action", "query"), ("format", "json"), ("formatversion", "2"),
        ("generator", "search"), ("gsrlimit", "2"), ("gsrsearch", q),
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
                kind: "encyclopedia",
                note: "",
                provider: "Wikipedia",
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
        if depth == 0 && let Some((measure, after)) = measurement(rest) {
            out.push_str(&measure);
            rest = after;
        } else if rest.starts_with("{{") || rest.starts_with("{|") {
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

/// Reads `{{convert|400|km|mi}}` as "400 km", since dropping it would leave a gap in the sentence.
fn measurement(s: &str) -> Option<(String, &str)> {
    let (inside, after) = s.strip_prefix("{{")?.split_once("}}")?;
    let mut parts = inside.split('|').map(str::trim);
    if !["convert", "cvt"].contains(&parts.next()?.to_lowercase().as_str()) || inside.contains("{{") {
        return None;
    }
    let (first, second) = (parts.next()?, parts.next()?);
    // Ranges look like {{convert|370|to|460|km}}.
    let text = match second {
        "to" | "-" | "–" | "and" | "by" | "x" => format!("{first} {second} {} {}", parts.next()?, parts.next()?),
        unit => format!("{first} {unit}"),
    };
    Some((text, after))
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

/// Biomedical papers. Retracted ones are left out, reviews come first and preprints are labelled.
async fn europe_pmc(http: &reqwest::Client, q: &str) -> Result<Vec<Source>, Busy> {
    let query = format!("({}) NOT PUB_TYPE:\"Retracted Publication\"", words(q));
    let found = get(http, "https://www.ebi.ac.uk/europepmc/webservices/rest/search", &[
        ("format", "json"), ("resultType", "core"), ("pageSize", "12"), ("query", &query),
    ])
    .await?;
    let mut papers: Vec<(u8, Source)> = found["resultList"]["result"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let types = r["pubTypeList"]["pubType"].to_string().to_lowercase();
            let (rank, kind, note) = if r["source"] == "PPR" || types.contains("preprint") {
                (2, "preprint", "Preprint, not peer reviewed")
            } else if types.contains("meta-analysis") || types.contains("systematic review") {
                (0, "journal", "Systematic review")
            } else {
                (1, "journal", "")
            };
            let journal = r["journalInfo"]["journal"]["title"].as_str().unwrap_or("Europe PMC");
            let year = r["pubYear"].as_str().unwrap_or("");
            Some((rank, Source {
                title: strip_tags(r["title"].as_str()?).trim_end_matches('.').into(),
                url: format!("https://europepmc.org/article/{}/{}", r["source"].as_str()?, r["id"].as_str()?),
                site: format!("{journal} {year}").trim().into(),
                kind,
                note,
                provider: "Europe PMC",
                text: abstract_of(r["abstractText"].as_str()?),
            }))
        })
        .collect();
    papers.sort_by_key(|(rank, _)| *rank);
    Ok(papers.into_iter().map(|(_, s)| s).filter(|s| on_topic(q, s)).take(3).collect())
}

/// The Directory of Open Access Journals: any subject, from journals it has vetted.
async fn doaj(http: &reqwest::Client, q: &str) -> Result<Vec<Source>, Busy> {
    let mut url = reqwest::Url::parse("https://doaj.org/api/search/articles/").expect("valid address");
    url.path_segments_mut().expect("has a path").pop_if_empty().push(&words(q));
    let found = get(http, url.as_str(), &[("pageSize", "10")]).await?;
    Ok(found["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let b = &r["bibjson"];
            let journal = b["journal"]["title"].as_str().unwrap_or("Open access journal");
            Some(Source {
                title: strip_tags(b["title"].as_str()?),
                url: format!("https://doaj.org/article/{}", r["id"].as_str()?),
                site: format!("{journal} {}", b["year"].as_str().unwrap_or("")).trim().into(),
                kind: "journal",
                note: "",
                provider: "DOAJ",
                text: abstract_of(b["abstract"].as_str()?),
            })
        })
        .filter(|s| on_topic(q, s))
        .take(3)
        .collect())
}

/// Peer-reviewed education research from the US Department of Education's ERIC library.
async fn eric(http: &reqwest::Client, q: &str) -> Result<Vec<Source>, Busy> {
    let query = format!("{} AND peerreviewed:T", words(q));
    let found = get(http, "https://api.ies.ed.gov/eric/", &[
        ("format", "json"), ("rows", "8"), ("search", &query), ("fields", "id,title,description,source,publicationdateyear"),
    ])
    .await?;
    Ok(found["response"]["docs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let year = r["publicationdateyear"].as_i64().map(|y| y.to_string()).unwrap_or_default();
            Some(Source {
                title: unescape(r["title"].as_str()?),
                url: format!("https://eric.ed.gov/?id={}", r["id"].as_str()?),
                site: format!("{} {year}", unescape(r["source"].as_str().unwrap_or("ERIC"))).trim().into(),
                kind: "education",
                note: "",
                provider: "ERIC",
                text: abstract_of(r["description"].as_str()?),
            })
        })
        .filter(|s| on_topic(q, s))
        .take(2)
        .collect())
}

/// Plain-language health topics written by the US National Library of Medicine.
async fn medline_plus(http: &reqwest::Client, q: &str) -> Result<Vec<Source>, Busy> {
    let query = words(q);
    let res = fetch(http, "https://wsearch.nlm.nih.gov/ws/query", &[("db", "healthTopics"), ("retmax", "2"), ("term", &query)]).await?;
    Ok(parse_medline(&res.text().await.map_err(|_| Busy)?))
}

fn parse_medline(xml: &str) -> Vec<Source> {
    let between = |s: &str, a: &str, b: &str| -> Option<String> {
        let rest = &s[s.find(a)? + a.len()..];
        Some(rest[..rest.find(b)?].to_string())
    };
    xml.split("<document ")
        .skip(1)
        .filter_map(|doc| {
            let field = |name: &str| between(doc, &format!("<content name=\"{name}\">"), "</content>").map(|v| {
                // Tags arrive escaped inside the XML. Keep paragraph ends as line breaks.
                strip_tags(&unescape(&v).replace("</p>", "\n").replace("</li>", "\n")).trim().to_string()
            });
            Some(Source {
                title: field("title")?,
                url: between(doc, "url=\"", "\"").filter(|u| u.starts_with("https://"))?,
                site: "MedlinePlus, US National Library of Medicine".into(),
                kind: "health",
                note: "",
                provider: "MedlinePlus",
                text: field("FullSummary")?.chars().take(EXCERPT).collect(),
            })
        })
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&amp;", "&")
}

/// Official country statistics: the latest few values of one World Bank series.
async fn world_bank(http: &reqwest::Client, series: &str) -> Result<Vec<Source>, Busy> {
    let safe = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_');
    let Some((country, indicator)) = series.trim().split_once('/').filter(|(c, i)| safe(c) && safe(i) && !c.contains('.')) else {
        return Ok(Vec::new());
    };
    let url = format!("https://api.worldbank.org/v2/country/{country}/indicator/{indicator}");
    let found = get(http, &url, &[("format", "json"), ("mrnev", "6")]).await?;
    Ok(parse_world_bank(&found, indicator).into_iter().collect())
}

fn parse_world_bank(found: &Value, indicator: &str) -> Option<Source> {
    let rows = found[1].as_array()?;
    let first = rows.first()?;
    let (name, place) = (first["indicator"]["value"].as_str()?, first["country"]["value"].as_str()?);
    let values: Vec<String> = rows
        .iter()
        .filter_map(|r| Some(format!("{} in {}", r["value"].as_f64()?, r["date"].as_str()?)))
        .collect();
    if values.is_empty() {
        return None;
    }
    Some(Source {
        title: format!("{name}: {place}"),
        url: format!("https://data.worldbank.org/indicator/{indicator}?locations={}", first["country"]["id"].as_str()?),
        site: "World Bank Open Data".into(),
        kind: "statistics",
        note: "",
        provider: "World Bank",
        text: format!("{name}, {place}: {}.", values.join(", ")),
    })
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
        assert_eq!(plain("orbits {{convert|400|km|mi|abbr=on}} up, or {{cvt|370|to|460|km}}"), "orbits 400 km up, or 370 to 460 km");
        assert_eq!(plain("[[broken"), "");
        assert_eq!(plain("a<ref"), "a");
    }

    #[test]
    fn medline_topics() {
        let xml = r#"<list><document rank="0" url="https://medlineplus.gov/x.html"><content name="title">&lt;span class="q"&gt;Flu&lt;/span&gt; Shot</content><content name="FullSummary">&lt;p&gt;It isn&#39;t live.&lt;/p&gt;&lt;p&gt;A &amp;amp; B&lt;/p&gt;</content></document><document url="http://bad"><content name="title">x</content></document></list>"#;
        let found = parse_medline(xml);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].title.as_str(), found[0].url.as_str()), ("Flu Shot", "https://medlineplus.gov/x.html"));
        assert!(found[0].text.starts_with("It isn't live.\nA &"));
        assert!(parse_medline("not xml").is_empty());
    }

    #[test]
    fn off_topic_papers_are_dropped() {
        let paper = |title: &str| Source { title: title.into(), url: String::new(), site: String::new(), kind: "journal", note: "", provider: "DOAJ", text: String::new() };
        assert!(on_topic("vaccine autism", &paper("Vaccination and autism: a cohort study")));
        assert!(!on_topic("vaccine autism", &paper("Mortality and antidepressants in autism")));
        assert!(!on_topic("homework student achievement", &paper("Student achievement in statistics labs")));
    }

    #[test]
    fn world_bank_series() {
        let row = |v: Value, y: &str| serde_json::json!({"indicator": {"value": "Life expectancy"}, "country": {"id": "IN", "value": "India"}, "date": y, "value": v});
        let good = serde_json::json!([{}, [row(72.2.into(), "2024"), row(Value::Null, "2023")]]);
        assert_eq!(parse_world_bank(&good, "SP").unwrap().text, "Life expectancy, India: 72.2 in 2024.");
        assert!(parse_world_bank(&serde_json::json!([{"message": []}]), "SP").is_none());
    }

    #[test]
    fn tags_are_removed() {
        assert_eq!(strip_tags("<h4>Aim</h4>H<sub>2</sub>O"), "AimH2O");
    }
}
