// game-module-cfg: target_os = "android"
//! Android: the prompt, over the title screen, when GitHub has a newer Starling release than this
//! one: the newest of the organisation's repository and Starling's own (starling_releases, which
//! also keeps Horizon Android's releases and preview builds out). Update downloads its APK and
//! hands it to Android's installer, which asks the player (and, the first time, to allow
//! installing from Starling) and offers to open the game again once it is in; Tomorrow asks again
//! in a day; No, at the next start. Only a release asks: a test build is signed with another key,
//! and the release could not install over it (`STARLING_UPDATE_TEST=<version>` makes one ask as
//! that version, to try the prompt).
use super::native_builds::{density, wrapped};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sunrise_client::{
    hud::HudBatch,
    starling_releases::{self as releases, Update as Release},
    ui_theme::{Face, Ui, color},
};
use winit::event::{Touch, TouchPhase};

/// How long Tomorrow keeps the prompt away.
const LATER: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, PartialEq)]
enum Stage {
    Ask,
    Downloading,
    /// The installer was shown; it may be shown again.
    Installing,
    Failed(String),
}

/// What the check and the download threads hand the game.
#[derive(Default)]
struct Shared {
    release: Option<Release>,
    done: u64,
    total: u64,
    /// The APK's name in files/updates/ once downloaded, or why it is not.
    downloaded: Option<Result<String, String>>,
}

/// 本次检查到的下载地址（R2 在前，GitHub 兜底）。
static RELEASE_SOURCES: std::sync::Mutex<Vec<(String, Option<String>)>> = std::sync::Mutex::new(Vec::new());

#[derive(Default)]
pub(super) struct UpdateOffer {
    started: bool,
    stage: Option<Stage>,
    shared: Arc<Mutex<Shared>>,
    cancel: Arc<AtomicBool>,
    /// The buttons as last drawn (UI units), at most three.
    buttons: Cell<[Option<[f32; 4]>; 3]>,
}

fn updates() -> PathBuf {
    sunrise_client::logging::private_home().join("updates")
}

/// Written by Tomorrow: the time (Unix seconds) before which the prompt is not made.
fn later() -> PathBuf {
    sunrise_client::logging::private_home().join("update-later")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A repository's latest release, as GitHub's API serves it.
fn latest(url: &str, current: &str) -> Result<serde_json::Value, String> {
    let text = ureq::get(url)
        .set("User-Agent", &format!("Starling/{current}"))
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// The newest Starling release on GitHub, when it is newer than `current` and has its APK: every
/// repository asked, an error only when none answered.
/// 本站的 `version.json`：`{"build":17,"version":"…","apk_name":"…","apk_url":"…",
/// "size":…,"sha256":"…"}`。比这个构建新才提示。
fn version_json() -> &'static str {
    sunrise_client_lib::ha_launcher::update::version_url()
}

fn check() -> Result<Option<Release>, String> {
    let text = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(8))
        .build()
        .get(version_json())
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let build = value
        .get("build")
        .and_then(serde_json::Value::as_u64)
        .and_then(|b| u32::try_from(b).ok())
        .ok_or("version.json 里没有 build 字段")?;
    if build <= sunrise_client_lib::ha_launcher::update::BUILD {
        return Ok(None);
    }
    let name = value
        .get("apk_name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut urls: Vec<String> = value
        .get("apk_urls")
        .and_then(serde_json::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|u| u.as_str())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    // 更新包（不含 JRE）与完整包的哈希/大小不同：选中它时要用它自己的校验值。
    let mut update_sha256: Option<String> = None;
    let mut update_size: Option<String> = None;
    if let Some(update) = value
        .get("apk_update_url")
        .and_then(serde_json::Value::as_str)
        && !update.is_empty()
    {
        urls.insert(0, update.to_owned());
        update_sha256 = value
            .get("apk_update_sha256")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        update_size = value
            .get("apk_update_size")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
    }
    if urls.is_empty()
        && let Some(single) = value.get("apk_url").and_then(serde_json::Value::as_str)
    {
        urls.push(single.to_owned());
    }
    let url = urls.first().cloned().unwrap_or_default();
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let size = value
        .get("size")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let size = size
        .split_whitespace()
        .next()
        .and_then(|n| n.parse::<f64>().ok())
        .map_or(0, |mib| (mib * 1_048_576.0) as u64);
    let sha256 = value
        .get("sha256")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let size = update_size
        .as_deref()
        .and_then(|s| s.split_whitespace().next())
        .and_then(|n| n.parse::<f64>().ok())
        .map_or(size, |mib| (mib * 1_048_576.0) as u64);
    // 完整包哈希：优先用 apk_full_sha256（`sha256` 可能描述的是更新包）。
    let full_sha256 = value
        .get("apk_full_sha256")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| sha256.clone());
    if let Ok(mut guard) = RELEASE_SOURCES.lock() {
        // 更新包用更新包自己的哈希，其余源用完整包的哈希。
        *guard = urls
            .iter()
            .enumerate()
            .map(|(index, url)| {
                let want = if index == 0 {
                    update_sha256.clone().or_else(|| full_sha256.clone())
                } else {
                    full_sha256.clone()
                };
                (url.clone(), want)
            })
            .collect();
    }
    let sha256 = update_sha256.or(sha256);
    Ok(Some(Release {
        version,
        name,
        url,
        size,
        sha256,
    }))
}

/// The release's APK into files/updates/, checked; its name there.
fn download(
    release: &Release,
    shared: &Mutex<Shared>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let ok = |n: &str| {
        !n.is_empty()
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    if !ok(&release.name) || !release.url.starts_with("https://") {
        return Err("更新包的文件名不对：{}".to_string());
    }
    let dir = updates();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = dir.join(format!("{}.part", release.name));
    // 逐个源尝试：CDN 缓存到旧文件、或某个源不可达时，换下一个而不是直接失败。
    let sources: Vec<(String, Option<String>)> = {
        let stored = RELEASE_SOURCES
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        if stored.is_empty() {
            vec![(release.url.clone(), release.sha256.clone())]
        } else {
            stored
        }
    };
    let mut last = String::from("下载失败，请稍后重试");
    for (url, want) in sources {
        if !url.starts_with("https://") {
            continue;
        }
        match one(&url, want.as_deref(), release, shared, cancel, &part) {
            Ok(()) => {
                std::fs::rename(&part, dir.join(&release.name)).map_err(|e| e.to_string())?;
                return Ok(release.name.clone());
            }
            Err(error) => {
                let _ = std::fs::remove_file(&part);
                last = error;
            }
        }
    }
    Err(last)
}

/// 下载 `url` 到 `part`，`want` 给了就校验哈希。
fn one(
    url: &str,
    want: Option<&str>,
    release: &Release,
    shared: &Mutex<Shared>,
    cancel: &AtomicBool,
    part: &std::path::Path,
) -> Result<(), String> {
    let response = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build()
        .get(url)
        .call()
        .map_err(|e| plain_reason(&e.to_string()))?;
    let total = response
        .header("Content-Length")
        .and_then(|l| l.parse().ok())
        .unwrap_or(release.size);
    {
        let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
        state.total = total;
        state.done = 0;
    }
    let mut body = response.into_reader();
    let mut file = std::fs::File::create(part).map_err(|e| format!("{}: {e}", part.display()))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    let mut done = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled.".into());
        }
        let n = body.read(&mut buffer).map_err(|e| plain_reason(&e.to_string()))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n])
            .map_err(|e| format!("{}: {e}", part.display()))?;
        done += n as u64;
        shared.lock().unwrap_or_else(PoisonError::into_inner).done = done;
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if done == 0 {
        return Err("下载的内容为空，请重试。".into());
    }
    if want.is_some_and(|want| want != got) {
        return Err("下载的文件校验不通过，请重试。".into());
    }
    Ok(())
}

/// 底层网络错误（ureq 的英文）折成一句中文，认不出的原样附上。
fn plain_reason(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    let detail = if lower.contains("timed out") {
        "连接超时，请检查网络后重试"
    } else if lower.contains("connection refused") {
        "连接被拒绝，服务器可能不可达"
    } else if lower.contains("dns") || lower.contains("resolve") {
        "域名解析失败"
    } else if lower.contains("reset") || lower.contains("closed") {
        "连接被中断"
    } else if lower.contains("ssl") || lower.contains("tls") || lower.contains("certificate") {
        "安全连接失败"
    } else if lower.contains("checksum") || lower.contains("damaged") {
        "下载内容校验不通过"
    } else {
        "下载失败，请稍后重试"
    };
    detail.to_owned()
}

impl crate::game::ClientGame<'_> {
    /// Once at start (the check, in the background), then the download while it runs.
    pub(super) fn poll_update_offer(&mut self) {
        let offer = &mut self.client.update_offer;
        if !offer.started {
            offer.started = true;
            // An update installed, or one left: the APK goes.
            let _ = std::fs::remove_dir_all(updates());
            let test = std::env::var("STARLING_UPDATE_TEST")
                .ok()
                .filter(|v| !v.is_empty());
            // 本站自己的更新通道：不再要求官方 releaseBuild 签名，也不比较 GitHub 的语义版本，
            // 只比官网 version.json 的 build 与这个构建的 build。
            let current = match (sunrise_client_lib::android::app_version(), test) {
                (_, Some(pretend)) => pretend,
                (Some((version, _)), None) => version,
                _ => return,
            };
            let until = std::fs::read_to_string(later())
                .ok()
                .and_then(|t| t.trim().parse::<u64>().ok());
            if until.is_some_and(|t| now() < t) {
                return;
            }
            let shared = offer.shared.clone();
            let _ = std::thread::Builder::new()
                .name("update check".into())
                .spawn(move || match check() {
                    Ok(release) => {
                        if let Some(r) = &release {
                            log::info!(
                                "Sunrise: Starling {} is out (this is {current})",
                                r.version
                            );
                        }
                        shared
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .release = release;
                    }
                    Err(e) => log::info!("Sunrise: could not look for a newer Starling: {e}"),
                });
            return;
        }
        let mut shared = offer.shared.lock().unwrap_or_else(PoisonError::into_inner);
        if offer.stage.is_none()
            && shared.release.is_some()
            && !offer.cancel.load(Ordering::Relaxed)
        {
            offer.stage = Some(Stage::Ask);
        }
        if offer.stage == Some(Stage::Downloading)
            && let Some(result) = shared.downloaded.take()
        {
            offer.stage = Some(match result {
                Ok(name) if sunrise_client_lib::android::install_update(&name) => Stage::Installing,
                Ok(_) => Stage::Failed("这台设备没有可用的安装器，没法自动安装更新。".into()),
                Err(e) => Stage::Failed(e),
            });
        }
    }

    /// Over the title only, and not over the offer of the Starling folder.
    fn update_offer_shown(&self) -> Option<Stage> {
        if self.client.title.0.is_none() || self.files_offer_shown().is_some() {
            return None;
        }
        self.client.update_offer.stage.clone()
    }

    fn release(&self) -> Option<Release> {
        self.client
            .update_offer
            .shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .release
            .clone()
    }

    /// A card in the middle of the title screen, the rest dimmed, as the folder's offer.
    pub(super) fn draw_update_offer(&self, batch: &mut HudBatch) {
        let Some(stage) = self.update_offer_shown() else {
            return;
        };
        let Some(release) = self.release() else {
            return;
        };
        let mb = |bytes: u64| format!("{:.0}", bytes as f64 / 1_000_000.0);
        let (done, total) = {
            let shared = self
                .client
                .update_offer
                .shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            (shared.done, shared.total.max(release.size))
        };
        let version = &release.version;
        let (title, body, buttons): (String, String, &[&str]) = match &stage {
            Stage::Ask => (
                format!("Starling {version} 有新版本"),
                format!(
                    "现在更新吗？会下载 {} MB，由 Android 覆盖安装；你的存档和设置都会保留。",
                    mb(release.size)
                ),
                &["更新", "明天", "不了"],
            ),
            Stage::Downloading => (
                format!("正在下载 Starling {version}"),
                format!("{} / {} MB", mb(done), mb(total)),
                &["取消"],
            ),
            Stage::Installing => (
                format!("安装 Starling {version}"),
                "请按 Android 的提示完成安装（第一次会要求允许「安装未知应用」）。\
                 装好后重新打开 Starling 即可。"
                    .into(),
                &["安装", "稍后"],
            ),
            Stage::Failed(e) => (
                "更新没有下载成功".into(),
                format!("{}\n网络错误：{}", release.url, plain_reason(e)),
                &["重试", "稍后"],
            ),
        };
        let mut ui = Ui::new(&self.client.gui.atlas, batch, (-1.0, -1.0));
        let (w, h) = (ui.w, ui.h);
        ui.fill(0.0, 0.0, w, h, color::with_alpha(color::bg(), 0.72));
        let card_w = (w - 48.0).min(470.0);
        let pad = 22.0;
        // 按字符换行：中文没有空格，失败信息里的 URL 也没有，按词分会溢出卡片。
        let max_w = card_w - 2.0 * pad;
        let mut lines: Vec<String> = Vec::new();
        for paragraph in body.split('\n') {
            let mut line = String::new();
            for ch in paragraph.chars() {
                let mut next = line.clone();
                next.push(ch);
                if !line.is_empty() && ui.measure(Face::Regular, 14.0, &next) > max_w {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(ch);
            }
            lines.push(line);
        }
        let bar = stage == Stage::Downloading;
        let button_h = 40.0;
        let card_h = pad
            + 26.0
            + 12.0
            + lines.len() as f32 * 21.0
            + if bar { 22.0 } else { 0.0 }
            + 22.0
            + button_h
            + pad;
        let (x, y) = ((w - card_w) / 2.0, ((h - card_h) / 2.0).max(8.0));
        ui.rounded(x, y, card_w, card_h, 14.0, color::bg());
        ui.border(x, y, card_w, card_h, 14.0, color::border());
        ui.text(
            Face::Semibold,
            18.0,
            x + pad,
            y + pad,
            color::text(),
            &title,
        );
        let mut ty = y + pad + 26.0 + 12.0;
        for line in &lines {
            ui.text(Face::Regular, 14.0, x + pad, ty, color::MUTED, line);
            ty += 21.0;
        }
        if bar {
            let bw = card_w - 2.0 * pad;
            let f = if total > 0 {
                (done as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            ui.rounded(x + pad, ty + 6.0, bw, 8.0, 4.0, color::raised());
            ui.rounded(
                x + pad,
                ty + 6.0,
                (bw * f).max(8.0),
                8.0,
                4.0,
                color::ACCENT,
            );
        }
        // The first button is the primary one, on the right; the others to its left.
        let by = y + card_h - pad - button_h;
        let gap = 12.0;
        let n = buttons.len() as f32;
        let bw = (card_w - 2.0 * pad - gap * (n - 1.0)) / n;
        let mut drawn = [None; 3];
        for (i, text) in buttons.iter().enumerate() {
            let bx = x + card_w - pad - bw - i as f32 * (bw + gap);
            let rect = [bx, by, bw, button_h];
            let (fill, ink) = if i == 0 && buttons.len() > 1 {
                (color::ACCENT, color::ON_ACCENT)
            } else {
                (color::raised(), color::text())
            };
            ui.rounded(rect[0], rect[1], rect[2], rect[3], 10.0, fill);
            ui.text_centered(
                Face::Semibold,
                15.0,
                rect[0] + rect[2] / 2.0,
                rect[1] + (rect[3] - 15.0) / 2.0 - 2.0,
                ink,
                text,
            );
            drawn[i] = Some(rect);
        }
        ui.finish();
        self.client.update_offer.buttons.set(drawn);
    }

    /// While the card shows it takes every touch; a lifted finger on a button acts.
    pub(super) fn update_offer_touch(&mut self, touch: &Touch) -> bool {
        let Some(stage) = self.update_offer_shown() else {
            return false;
        };
        if touch.phase != TouchPhase::Ended {
            return true;
        }
        let [w, h] = self.touch_size();
        let d = density(w as f32, h as f32);
        let p = [touch.location.x as f32 / d, touch.location.y as f32 / d];
        let inside = |r: [f32; 4]| {
            p[0] >= r[0] && p[0] <= r[0] + r[2] && p[1] >= r[1] && p[1] <= r[1] + r[3]
        };
        let Some(button) = self
            .client
            .update_offer
            .buttons
            .get()
            .iter()
            .position(|r| r.is_some_and(inside))
        else {
            return true;
        };
        let release = self.release();
        let offer = &mut self.client.update_offer;
        match (stage, button) {
            (Stage::Ask | Stage::Failed(_), 0) => {
                if let Some(release) = release {
                    offer.stage = Some(Stage::Downloading);
                    offer.cancel.store(false, Ordering::Relaxed);
                    let shared = offer.shared.clone();
                    let cancel = offer.cancel.clone();
                    {
                        let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
                        s.done = 0;
                        s.downloaded = None;
                    }
                    let _ = std::thread::Builder::new()
                        .name("update download".into())
                        .spawn(move || {
                            let result = download(&release, &shared, &cancel);
                            if let Err(e) = &result {
                                log::warn!("Sunrise: the update did not download: {e}");
                            }
                            shared
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .downloaded = Some(result);
                        });
                }
            }
            (Stage::Ask, 1) => {
                let _ = std::fs::write(later(), (now() + LATER.as_secs()).to_string());
                offer.stage = None;
                offer.cancel.store(true, Ordering::Relaxed);
            }
            (Stage::Installing, 0) => {
                if let Some(release) = release
                    && !sunrise_client_lib::android::install_update(&release.name)
                {
                    offer.stage = Some(Stage::Failed(
                        "Android has no installer that takes the update.".into(),
                    ));
                }
            }
            // Cancel, No, Later: asked again at the next start.
            _ => {
                offer.cancel.store(true, Ordering::Relaxed);
                offer.stage = None;
            }
        }
        true
    }
}
