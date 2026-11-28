use anyhow::{bail, Context, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const REPO: &str = "AzulKypers/mania-renderer";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    pub asset: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn parse_version(v: &str) -> Vec<u32> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .map_while(|p| p.parse::<u32>().ok())
        .collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (mut a, mut b) = (parse_version(candidate), parse_version(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

fn latest_json() -> Result<serde_json::Value> {
    if let Ok(path) = std::env::var("MR_UPDATE_JSON") {
        let text = std::fs::read_to_string(path)?;
        return Ok(serde_json::from_str(&text)?);
    }
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let response = ureq::get(&url)
        .set("User-Agent", "mania-renderer-updater")
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(15))
        .call()
        .context("could not reach GitHub")?;
    let text = response.into_string()?;
    Ok(serde_json::from_str(&text)?)
}

pub fn check() -> Result<Option<Release>> {
    let json = latest_json()?;
    let tag = json["tag_name"].as_str().unwrap_or_default();
    if tag.is_empty() || json["draft"].as_bool() == Some(true) || json["prerelease"].as_bool() == Some(true) {
        return Ok(None);
    }
    if !is_newer(tag, current_version()) {
        return Ok(None);
    }
    let asset = json["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let name = a["name"].as_str()?.to_lowercase();
            let url = a["browser_download_url"].as_str()?.to_string();
            name.ends_with(".zip").then_some((name, url))
        })
        .max_by_key(|(name, _)| name.contains("windows") as u8)
        .map(|(_, url)| url);
    Ok(Some(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        notes: json["body"].as_str().unwrap_or_default().trim().to_string(),
        page: json["html_url"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| format!("https://github.com/{REPO}/releases/latest")),
        asset: if cfg!(windows) { asset } else { None },
    }))
}

fn download(url: &str, to: &Path, progress: &dyn Fn(i32)) -> Result<()> {
    if let Some(local) = url.strip_prefix("file:") {
        std::fs::copy(local, to)?;
        progress(100);
        return Ok(());
    }
    let response = ureq::get(url)
        .set("User-Agent", "mania-renderer-updater")
        .call()
        .context("could not download the update")?;
    let total: u64 = response
        .header("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut reader = response.into_reader();
    let mut file = std::fs::File::create(to)?;
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    let mut last = -1;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        done += n as u64;
        let pct = if total > 0 { (done * 100 / total) as i32 } else { 0 };
        if pct != last {
            last = pct;
            progress(pct);
        }
    }
    Ok(())
}

fn old_path(exe: &Path) -> PathBuf {
    exe.with_extension("old")
}

pub fn remove_leftovers() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_path(&exe));
    }
}

pub fn install(release: &Release, progress: &dyn Fn(i32)) -> Result<PathBuf> {
    let Some(url) = &release.asset else {
        bail!("this release has no Windows download");
    };
    let tmp = crate::job::data_dir().join("tmp");
    std::fs::create_dir_all(&tmp)?;
    let archive = tmp.join("update.zip");
    download(url, &archive, progress)?;
    let exe = std::env::current_exe()?;
    let exe_name = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "mania-renderer.exe".into());
    let staged = exe.with_extension("new");
    {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&archive)?)?;
        let mut found = false;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name().replace('\\', "/").to_lowercase();
            let file = name.rsplit('/').next().unwrap_or("");
            if file == exe_name || file == "mania-renderer.exe" {
                let mut out = std::fs::File::create(&staged)?;
                std::io::copy(&mut entry, &mut out)?;
                found = true;
                break;
            }
        }
        if !found {
            let _ = std::fs::remove_file(&archive);
            bail!("the download does not contain mania-renderer.exe");
        }
    }
    let _ = std::fs::remove_file(&archive);
    let old = old_path(&exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).context("could not move the current program")?;
    if let Err(e) = std::fs::rename(&staged, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(e).context("could not put the new version in place");
    }
    Ok(exe)
}

pub fn restart(exe: &Path) {
    let mut cmd = std::process::Command::new(exe);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    let _ = cmd.spawn();
}
