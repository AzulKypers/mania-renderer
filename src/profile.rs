use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub identifier: String,
    pub name: String,
    pub colour: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: u64,
    pub username: String,
    pub url: String,
    pub country_code: String,
    pub country_name: String,
    pub team_name: String,
    pub team_short: String,
    pub global_rank: Option<u64>,
    pub country_rank: Option<u64>,
    pub pp: f64,
    pub accuracy: f64,
    pub level: u32,
    pub level_progress: u32,
    pub play_count: u64,
    pub title: String,
    pub colour: String,
    pub hue: Option<u32>,
    pub groups: Vec<Group>,
    pub supporter: bool,
    pub mode: String,
    pub fetched_at: String,
}

pub fn dir() -> PathBuf {
    crate::job::data_dir().join("profile")
}

pub fn file(name: &str) -> PathBuf {
    dir().join(name)
}

pub fn load() -> Option<Profile> {
    let text = std::fs::read_to_string(file("profile.json")).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn user_segment(link: &str) -> Option<String> {
    let link = link.trim().trim_end_matches('/');
    if link.is_empty() {
        return None;
    }
    if link.chars().all(|c| c.is_ascii_digit()) {
        return Some(link.to_string());
    }
    let lower = link.to_lowercase();
    if !lower.contains("osu.ppy.sh") {
        return None;
    }
    let path = link.split("osu.ppy.sh").nth(1)?;
    let parts: Vec<&str> = path.split(['/', '?', '#']).filter(|p| !p.is_empty()).collect();
    let idx = parts.iter().position(|p| p.eq_ignore_ascii_case("users") || p.eq_ignore_ascii_case("u"))?;
    let seg = parts.get(idx + 1)?;
    Some(seg.to_string())
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let ent = &rest[1..end];
        let rep = match ent {
            "quot" => Some('"'),
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match rep {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn get(url: &str) -> Result<ureq::Response> {
    ureq::get(url)
        .set("User-Agent", "Mozilla/5.0 (compatible; mania-renderer)")
        .timeout(std::time::Duration::from_secs(20))
        .call()
        .with_context(|| format!("could not open {url}"))
}

fn download(url: &str, to: &Path) -> Result<()> {
    let mut data = Vec::new();
    get(url)?.into_reader().take(20 * 1024 * 1024).read_to_end(&mut data)?;
    if data.is_empty() {
        bail!("empty file");
    }
    std::fs::write(to, data)?;
    Ok(())
}

pub fn fetch(link: &str) -> Result<Profile> {
    let seg = user_segment(link).context("this is not an osu! profile link")?;
    let page = get(&format!("https://osu.ppy.sh/users/{seg}/mania"))?.into_string()?;
    let marker = "data-initial-data=\"";
    let start = page.find(marker).context("the profile page could not be read")? + marker.len();
    let end = start + page[start..].find('"').context("the profile page could not be read")?;
    let data: serde_json::Value = serde_json::from_str(&unescape(&page[start..end]))?;
    let u = &data["user"];
    if u["username"].as_str().is_none() {
        bail!("the user was not found");
    }
    let st = &u["statistics"];
    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    let mut p = Profile {
        id: u["id"].as_u64().unwrap_or(0),
        username: s(&u["username"]),
        url: link.trim().to_string(),
        country_code: s(&u["country_code"]),
        country_name: s(&u["country"]["name"]),
        team_name: s(&u["team"]["name"]),
        team_short: s(&u["team"]["short_name"]),
        global_rank: st["global_rank"].as_u64(),
        country_rank: st["country_rank"].as_u64(),
        pp: st["pp"].as_f64().unwrap_or(0.0),
        accuracy: st["hit_accuracy"].as_f64().unwrap_or(0.0),
        level: st["level"]["current"].as_u64().unwrap_or(0) as u32,
        level_progress: st["level"]["progress"].as_u64().unwrap_or(0) as u32,
        play_count: st["play_count"].as_u64().unwrap_or(0),
        title: s(&u["title"]),
        colour: s(&u["profile_colour"]),
        hue: u["profile_hue"].as_u64().map(|h| h as u32),
        groups: u["groups"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|g| Group {
                        identifier: s(&g["short_name"]),
                        name: s(&g["name"]),
                        colour: s(&g["colour"]),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        supporter: u["is_supporter"].as_bool().unwrap_or(false),
        mode: s(&data["current_mode"]),
        fetched_at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
    };
    if p.mode.is_empty() {
        p.mode = "mania".into();
    }
    let tmp = crate::job::data_dir().join("profile.tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    if let Some(url) = u["avatar_url"].as_str() {
        let url = if url.starts_with('/') { format!("https://osu.ppy.sh{url}") } else { url.to_string() };
        download(&url, &tmp.join("avatar.img")).context("could not download the avatar")?;
    }
    if let Some(url) = u["cover_url"].as_str().or_else(|| u["cover"]["url"].as_str()) {
        let _ = download(url, &tmp.join("cover.img"));
    }
    if !p.country_code.is_empty() {
        let _ = download(&format!("https://osu.ppy.sh/images/flags/{}.png", p.country_code), &tmp.join("flag.img"));
    }
    if let Some(url) = u["team"]["flag_url"].as_str() {
        let _ = download(url, &tmp.join("team.img"));
    }
    std::fs::write(tmp.join("profile.json"), serde_json::to_string_pretty(&p)?)?;
    let _ = std::fs::remove_dir_all(dir());
    std::fs::rename(&tmp, dir())?;
    Ok(p)
}

pub fn clear() {
    let _ = std::fs::remove_dir_all(dir());
}
