//! Android: setting the game up on the phone when its resources are not there (or did not
//! load), in place of the loading failure. Sign in with the Microsoft account that owns the game
//! (accounts.rs) or play offline, the official files fetched, then prepared on the phone
//! (preparer.rs); or the resources prepared on a computer, picked as before. Drawn with the
//! embedded Sunrise font: the game's own is part of what is missing. While it waits, water to fish in (fishing.rs), and the
//! game's settings, drawn in the low-budget skin the app carries (packaging/lowbudget).
mod account_form;
pub(super) mod fishing;
#[cfg(target_os = "android")]
mod onboarding;
use account_form::{Form, Kind};

use super::{Audio, Loading, UiResources};
use std::cell::Cell;
use std::time::Instant;
use sunrise_client::{
    accounts::{self, Files, State},
    hud::HudBatch,
    preparer::{self, Stage},
    ui_theme::{Face, Ui, color},
};
use winit::event::{Touch, TouchPhase};

/// What the screen offers now.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    /// Before anything: the Starling folder the title screen offers too (files_offer.rs), so the
    /// game's files are where a player can reach them, and a bug report's log with them.
    #[cfg(target_os = "android")]
    Folder(super::files_offer::Stage),
    /// Horizon Android is on the phone: its worlds and resource packs can come over
    /// (SunriseImport.java). True once its folder was asked for: they are arriving.
    #[cfg(target_os = "android")]
    Sunrise(bool),
    /// Nothing under way: sign in, play offline, or bring resources from a computer.
    Start,
    /// Play offline chosen: whether the player is sure (most servers need a sign-in).
    Offline,
    /// The active provider's request or saved sign-in renewal.
    Talking(String),
    AccountForm,
    /// 皮肤站登录：账号下有多个角色，等玩家选一个（选完才保存账号）。
    ChooseProfile(Vec<accounts::Profile>),

    /// The player signs in elsewhere with `code`.
    Code {
        code: String,
        link: String,
    },
    /// The official files on their way: files and bytes so far, and in all.
    CheckingFiles,
    Download(accounts::Progress),
    /// Java on its way: bytes so far, and in all.
    Java(u64, u64, Option<std::time::Instant>),
    Unpacking,
    /// sunrise-prepare's last line.
    Preparing(String),
    /// First setup completed: choose what the app opens on subsequent starts.
    #[cfg(target_os = "android")]
    StartupScreen {
        directly: bool,
        error: Option<String>,
    },
    /// Prepared: the game loads.
    Done,
    /// The last attempt failed, and why.
    Failed(String),
    /// The prepared files are there and the game didn't load with the native mods on: their content
    /// refused it (a recipe naming an item nothing registers, say, which Sunrise refuses the whole
    /// load for). Not the files to set up again, which the start screen offered (2026-11-28).
    /// The native mods whose packages hold what failed (`game::native_mods_failing`): turning them
    /// off lets the others play. Empty when none can be told: then the start goes without them all.
    #[cfg(target_os = "android")]
    ModsFailed {
        failure: String,
        mods: Vec<String>,
    },
    /// The sign-in failed (an account without the game, say): playing offline is offered too.
    SignInFailed(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    /// The Starling folder: Android's setting that allows it, or, allowed, the restart that moves
    /// the files.
    #[cfg(target_os = "android")]
    Folder,
    /// Not now (asked again on the title screen only if not turned down), or Later.
    #[cfg(target_os = "android")]
    FolderLater,
    /// Horizon Android's folder in the system's picker (again, if the player came back without
    /// picking it).
    #[cfg(target_os = "android")]
    Sunrise,
    /// Skip, or Next once its files are on their way: not offered again.
    #[cfg(target_os = "android")]
    SunriseDone,
    SignIn,
    Ely,
    /// 皮肤站（LittleSkin）登录。
    LittleSkinSignIn,
    AccountBack,
    SubmitForm,
    /// 皮肤站多角色：选择第 i 个角色。
    ChooseProfile(usize),
    Register,
    Reveal,
    CancelSignIn,
    /// Play offline: asks first, then the files are fetched without a sign-in.
    Offline,
    PlayOffline,
    /// Back from the question to the start.
    NotOffline,
    OpenLink,
    CopyCode,
    /// Pick the resources prepared on a computer (as the loading failure did).
    Pick,
    /// After a failure: the step that failed, again.
    Retry,
    /// After the native mods stopped the load: the next start goes without them.
    #[cfg(target_os = "android")]
    WithoutNativeMods,
    /// After the native mods stopped the load: the ones whose files failed are turned off, and the
    /// next start plays the others.
    #[cfg(target_os = "android")]
    TurnOffFailing,
    /// While it waits: to the water, back from it, or to the game's settings.
    Fish,
    Back,
    Settings,
    Diagnostics,
    #[cfg(target_os = "android")]
    FinishOnboarding(bool),
}

/// `pub` for the joined pair's tests (crates/sunrise-client/src/cut_layout), which build a
/// `Loading` with an empty one.
#[derive(Default)]
pub struct Setup {
    /// The saved sign-in renewed, once.
    resumed: bool,
    /// The Starling folder's setting opened, waiting for the player to come back from it.
    #[cfg(target_os = "android")]
    folder_asked: bool,
    /// The Starling folder put off for this start (Later).
    #[cfg(target_os = "android")]
    folder_later: bool,
    /// Whether Horizon Android is installed, asked of Android once.
    #[cfg(target_os = "android")]
    sunrise_installed: Cell<Option<bool>>,
    /// Its folder asked for: its worlds and packs are on their way to the import inbox.
    #[cfg(target_os = "android")]
    sunrise_picked: bool,
    /// Play offline tapped: the question shows.
    offline_asked: bool,
    form: Option<Form>,
    provider: Option<Kind>,
    dismiss_signin_error: bool,
    /// 需要让玩家看到的一条提示（例如系统里没有文件选择器）。
    notice: Option<String>,
    cancelled: bool,
    offline_saved: bool,
    held: std::collections::HashSet<winit::keyboard::KeyCode>,
    /// Prepared once already: what it made did not load either (the failure says why), so it is
    /// not prepared again unasked.
    prepared: bool,
    /// Prepared and loading: the setup stays up until the menu's font is there (the loading
    /// screen without it draws every letter as an empty box).
    pub(super) starting: bool,
    #[cfg(target_os = "android")]
    onboarding: Option<onboarding::Onboarding>,
    /// The buttons as last drawn (dp): rectangle and what it does.
    /// 16 个位置：皮肤站多角色时角色按钮 + 返回 + 诊断（诊断固定占最后一个）。
    buttons: Cell<[Option<([f32; 4], Action)>; 16]>,
    fishing: fishing::Fishing,
    /// The water as last drawn (dp), while there is a wait to pass.
    pond: Cell<Option<[f32; 4]>>,
    /// Out fishing (the water over the screen), not on the card.
    fishing_open: bool,
    /// The low-budget skin put on the menus, once.
    skinned: bool,
    /// The skin loading off the window's thread: its atlas waits for the renderer's word on the
    /// GPU's largest texture (`hud::atlas_limit`), and the renderer is built on this thread.
    skin: Option<std::thread::JoinHandle<Option<SkinLoad>>>,
}

/// The unpacked skin's folder and its menus, or why they did not load.
type SkinLoad = (
    std::path::PathBuf,
    Result<UiResources, String>,
    sunrise_assets::resource_source::ResourceSource,
);

fn setup_density(width: u32, height: u32) -> f32 {
    (width as f32 / 1040.0)
        .min(height as f32 / 700.0)
        .clamp(1.0, 4.0)
}

impl Setup {
    pub(in crate::game) fn onboarding_pending(&self) -> bool {
        #[cfg(target_os = "android")]
        return self.onboarding.is_some();
        #[cfg(not(target_os = "android"))]
        false
    }

    pub(in crate::game) fn onboarding_visible(&self) -> bool {
        #[cfg(target_os = "android")]
        return self.onboarding.as_ref().is_some_and(|setup| setup.visible);
        #[cfg(not(target_os = "android"))]
        false
    }

    pub(in crate::game) fn onboarding_already_chosen(&self) -> bool {
        #[cfg(target_os = "android")]
        return self.onboarding.as_ref().is_some_and(|setup| setup.chosen);
        #[cfg(not(target_os = "android"))]
        false
    }

    /// How soon the screen draws again: often while the water or the settings show.
    pub(super) fn frame(&self, settings_open: bool) -> std::time::Duration {
        let lively = self.pond.get().is_some() || settings_open;
        std::time::Duration::from_millis(if lively { 33 } else { 400 })
    }
}

/// Whether the step is a wait worth passing (the water shows).
fn waiting(step: &Step) -> bool {
    matches!(
        step,
        Step::CheckingFiles
            | Step::Download(_)
            | Step::Java(..)
            | Step::Unpacking
            | Step::Preparing(_)
    )
}

fn step(setup: &Setup, failure: &str, resources: bool) -> Step {
    // Only Android opens native mods' own libraries (`ModsFailed`).
    #[cfg(not(target_os = "android"))]
    let _ = resources;
    #[cfg(target_os = "android")]
    if let Some(onboarding) = setup.onboarding.as_ref().filter(|setup| setup.visible) {
        return Step::StartupScreen {
            directly: onboarding.directly,
            error: onboarding.error.clone(),
        };
    }
    if setup.starting {
        return Step::Done;
    }
    // The prepared files load, and native mods were opened with them: what failed is theirs.
    #[cfg(target_os = "android")]
    if resources
        && preparer::stage() == Stage::Idle
        && !sunrise_client::android::native_libs_opened().is_empty()
    {
        return Step::ModsFailed {
            failure: failure.to_owned(),
            mods: crate::game::client_side::native_builds::native_mods_failing(failure),
        };
    }
    if setup.prepared && preparer::stage() == Stage::Idle {
        return Step::Failed(format!("已准备的游戏文件加载失败：{failure}"));
    }
    match preparer::stage() {
        Stage::Java(done, total, started) => return Step::Java(done, total, Some(started)),
        Stage::Unpacking => return Step::Unpacking,
        Stage::Preparing(line) => return Step::Preparing(line),
        Stage::Done => return Step::Done,
        Stage::Failed(e) => return Step::Failed(e),
        Stage::Idle => {}
    }
    match accounts::files() {
        Files::Checking => return Step::CheckingFiles,
        Files::Downloading(progress) => return Step::Download(progress),
        Files::Failed(e) => return Step::Failed(e),
        // Ready: the preparing starts by itself (poll_setup).
        Files::Ready => return Step::Java(0, 0, None),
        Files::Missing => {}
    }
    if setup.form.is_some() {
        return Step::AccountForm;
    }
    account_step(setup, accounts::state())
}
fn account_step(setup: &Setup, state: State) -> Step {
    if setup.offline_asked {
        return Step::Offline;
    }
    if setup.cancelled
        && matches!(
            state,
            State::Offline | State::OfflineProfile(_) | State::SignedIn(_)
        )
    {
        return Step::Start;
    }
    match state {
        State::Failed(_) if setup.dismiss_signin_error => Step::Start,
        // Play offline tapped, at the start or after a failed sign-in: the question.
        State::Offline | State::OfflineProfile(_) | State::Failed(_) if setup.offline_asked => {
            Step::Offline
        }
        State::Offline | State::OfflineProfile(_) => {
            #[cfg(target_os = "android")]
            if let Some(stage) = folder_offer(setup) {
                return Step::Folder(stage);
            }
            // After the folder: what comes over lands in the game folder that stays.
            #[cfg(target_os = "android")]
            if sunrise_offer(setup) {
                return Step::Sunrise(setup.sunrise_picked);
            }
            Step::Start
        }
        State::Resuming => Step::Talking(tr("restoring")),
        State::Starting => Step::Talking(tr(match setup.provider {
            Some(Kind::Ely) => "ely_working",
            Some(Kind::LittleSkin) => "littleskin_working",
            _ => "requesting_code",
        })),
        State::Progress(stage) => Step::Talking(sunrise_client::lang::get(stage.key())),
        State::SignedIn(_) => Step::Talking(tr("setup.preparing")),
        State::Code { code, link } => Step::Code { code, link },
        State::Choosing(profiles) => Step::ChooseProfile(profiles),
        State::Failed(e) => Step::SignInFailed(if e.starts_with("starling.account.") {
            sunrise_client::lang::get(&e)
        } else {
            e
        }),
    }
}

/// The Starling folder's offer where it stands, while the game folder is still the app's own
/// files and the player has not turned it down.
#[cfg(target_os = "android")]
fn folder_offer(setup: &Setup) -> Option<super::files_offer::Stage> {
    use super::files_offer::{Stage, declined};
    let private = sunrise_client::logging::game_home() == sunrise_client::logging::private_home();
    if !private || setup.folder_later || declined().exists() {
        return None;
    }
    Some(if crate::android::file_access_allowed() {
        Stage::Restart
    } else if setup.folder_asked {
        Stage::Waiting
    } else {
        Stage::Ask
    })
}

/// Written once the player answered Horizon Android's offer (Next or Skip here, Done or Not now
/// over the title, game/files_offer.rs): it is not made again. It came back on every start until
/// the worlds came over, and a player keeping Horizon Android installed saw it every time.
#[cfg(target_os = "android")]
pub(super) fn sunrise_answered() -> std::path::PathBuf {
    sunrise_client::logging::private_home().join("sunrise-android-import-answered")
}

/// Answered in this start (the file above may not be writable).
#[cfg(target_os = "android")]
pub(super) static SUNRISE_LATER: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether to offer Horizon Android's worlds and packs: it is installed, and not answered yet.
#[cfg(target_os = "android")]
fn sunrise_offer(setup: &Setup) -> bool {
    if sunrise_answered().exists() || SUNRISE_LATER.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    setup.sunrise_installed.get().unwrap_or_else(|| {
        let installed = crate::android::sunrise_android_installed();
        setup.sunrise_installed.set(Some(installed));
        installed
    })
}

fn mb(bytes: u64) -> String {
    format!("{:.0}", bytes as f64 / 1_000_000.0)
}

fn duration(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60)
    } else {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    }
}

fn transfer_details(
    received: u64,
    remaining: u64,
    elapsed: std::time::Duration,
    stalled: bool,
) -> String {
    let mut details = format!("已用 {}", duration(elapsed.as_secs()));
    if stalled {
        details.push_str(" · 等待下一个文件完成");
    } else if received > 0 && elapsed.as_secs() >= 3 {
        let rate = received as f64 / elapsed.as_secs_f64();
        let remaining = duration((remaining as f64 / rate).ceil() as u64);
        details = format!(
            "平均 {:.2} MB/s · {details} · 剩余 ~{remaining}",
            rate / 1_000_000.0
        );
    }
    details
}

/// What the step says: title, body, and the line under it.
fn texts(step: &Step) -> (&'static str, String, Option<String>) {
    match step {
        #[cfg(target_os = "android")]
        Step::Folder(stage) => {
            let [title, body, ..] = super::files_offer::texts(*stage);
            (title, body.into(), None)
        }
        #[cfg(target_os = "android")]
        Step::Sunrise(false) => (
            "从 Horizon Android 迁移过来？",
            "Horizon Android 现已并入 Starling：把世界与资源包带过来吧。请先关闭 Horizon Android，在打开的文件夹中点「使用此文件夹」并「允许」。"
                .into(),
            Some("文件会复制过去，Horizon Android 原有的保留不动。".into()),
        ),
        #[cfg(target_os = "android")]
        Step::Sunrise(true) => (
            "从 Horizon Android 迁移过来？",
            "世界与资源包正在迁移：顶部通知会显示每个添加的内容。完成后点「下一步」。"
                .into(),
            None,
        ),
        Step::Start => ("设置 Starling", tr("setup.intro"), None),
        Step::Offline => (
            "确定吗？",
            "你将无法在大多数服务器上游玩！强烈建议用 Microsoft 账号登录。"
                .into(),
            None,
        ),
        Step::Talking(message) => ("设置 Starling", message.clone(), None),
        Step::AccountForm => ("设置 Starling", String::new(), None),
        Step::ChooseProfile(profiles) => (
            "选择角色",
            "该皮肤站账号下有多个角色，请选择要登录的角色。".into(),
            (profiles.len() > 12).then(|| {
                format!(
                    "共 {} 个角色，这里只显示前 12 个；其余请先在皮肤站删掉不用的角色。",
                    profiles.len()
                )
            }),
        ),
        Step::Code { link, .. } => (
            "用 Microsoft 账号登录",
            format!("请在 {link} 输入此代码："),
            Some(tr("waiting_browser")),
        ),
        Step::CheckingFiles => (
            "正在检查游戏文件",
            if sunrise_client_lib::accounts::download_source_label().is_some() {
                "正在核对版本与资源清单。".to_owned()
            } else {
                "正在测速选择下载源，然后核对版本与资源清单。".to_owned()
            },
            None,
        ),
        Step::Download(progress) => (
            "正在下载游戏",
            match sunrise_client_lib::accounts::download_source_label() {
                Some("mirror") => "来自国内镜像（BMCLAPI），逐个文件校验。",
                Some(_) => "来自官方服务器（Mojang），逐个文件校验。",
                None if progress.transfer_started.is_some() => "正在下载并校验游戏文件。",
                None => "正在选择下载源…",
            }
            .to_owned(),
            Some(if let Some(started) = progress.transfer_started {
                let stalled = progress
                    .last_transfer
                    .unwrap_or(started)
                    .elapsed()
                    .as_secs()
                    >= 15;
                let details = transfer_details(
                    progress.downloaded_bytes,
                    progress.bytes_total.saturating_sub(progress.bytes),
                    started.elapsed(),
                    stalled,
                );
                format!(
                    "{} / {} MB · {} / {} 个文件\n{details}",
                    mb(progress.bytes),
                    mb(progress.bytes_total),
                    progress.files,
                    progress.files_total
                )
            } else {
                format!(
                    "正在检查已有文件 · {} / {}",
                    progress.files, progress.files_total
                )
            }),
        ),
        Step::Java(done, total, started) => (
            "正在下载 Java",
            "需要 Java 才能在本机准备游戏文件。".into(),
            started.map(|started| {
                format!(
                    "{} / {} MB\n{}",
                    mb(*done),
                    mb(*total),
                    transfer_details(*done, total.saturating_sub(*done), started.elapsed(), false)
                )
            }),
        ),
        Step::Unpacking => ("正在准备游戏", "正在解压 Java。".into(), None),
        Step::Preparing(line) => (
            "正在准备游戏",
            "需要几分钟，请保持 Starling 打开。".into(),
            Some(line.clone()),
        ),
        #[cfg(target_os = "android")]
        Step::StartupScreen { error, .. } => (
            "Starling 已就绪",
            "可以打开启动器，也可以直接进游戏。Starling 会记住你的选择，随时可在「设置 > 启动器」更改。"
                .into(),
            error.as_deref().map(readable_failure),
        ),
        Step::Done => (
            "正在启动 Starling",
            "游戏文件已就绪。".into(),
            None,
        ),
        Step::Failed(e) | Step::SignInFailed(e) => ("出了点问题", readable_failure(e), None),
        #[cfg(target_os = "android")]
        Step::ModsFailed { failure, mods } => (
            "原生模组导致游戏无法启动",
            if mods.is_empty() {
                "游戏文件没有问题。某个原生模组的内容加载失败，游戏无法带它启动。请先「不使用原生模组启动」，然后在「模组」页面把它关闭或更新。"
                    .into()
            } else {
                format!(
                    "游戏文件没有问题。{} 的内容加载失败，游戏无法带它启动。请把它关闭后用其他模组游玩，或稍后更新它。",
                    mods.join(", ")
                )
            },
            Some(readable_failure(
                &failure.lines().take(4).collect::<Vec<_>>().join("\n"),
            )),
        ),
    }
}

/// The fraction done, for the bar.
fn fraction(step: &Step) -> Option<f32> {
    match step {
        Step::Download(progress) if progress.bytes_total > 0 => {
            Some((progress.bytes as f64 / progress.bytes_total as f64) as f32)
        }
        Step::Java(bytes, total, _) if *total > 0 => Some((*bytes as f64 / *total as f64) as f32),
        _ => None,
    }
}

/// The buttons, the main one first (drawn on the right).
fn buttons(step: &Step) -> Vec<(String, Action)> {
    let literal = |text: &str, action| (text.to_owned(), action);
    match step {
        #[cfg(target_os = "android")]
        Step::Folder(stage) => {
            let [_, _, primary, other] = super::files_offer::texts(*stage);
            vec![
                literal(primary, Action::Folder),
                literal(other, Action::FolderLater),
            ]
        }
        #[cfg(target_os = "android")]
        Step::Sunrise(false) => vec![
            literal("迁移过来", Action::Sunrise),
            literal("跳过", Action::SunriseDone),
        ],
        #[cfg(target_os = "android")]
        Step::Sunrise(true) => vec![
            literal("下一步", Action::SunriseDone),
            literal("重新选择文件夹", Action::Sunrise),
        ],
        #[cfg(target_os = "android")]
        Step::StartupScreen { .. } => vec![
            literal("游戏", Action::FinishOnboarding(true)),
            literal("启动器", Action::FinishOnboarding(false)),
        ],
        // The online build (accounts::OFFLINE off): a Microsoft account only.
        Step::Start if !accounts::OFFLINE => vec![
            (tr("setup.microsoft"), Action::SignIn),
            (tr("setup.import"), Action::Pick),
        ],
        Step::Start => vec![
            (tr("setup.microsoft"), Action::SignIn),
            (tr("setup.ely_title"), Action::Ely),
            ("LittleSkin".to_owned(), Action::LittleSkinSignIn),
            (tr("setup.offline_title"), Action::Offline),
            (tr("setup.import"), Action::Pick),
        ],
        Step::Offline => vec![
            (tr("setup.offline_title"), Action::PlayOffline),
            (tr("back"), Action::NotOffline),
        ],
        Step::ChooseProfile(profiles) => {
            let mut out: Vec<(String, Action)> = profiles
                .iter()
                .take(12)
                .enumerate()
                .map(|(i, profile)| (profile.name.clone(), Action::ChooseProfile(i)))
                .collect();
            out.push((tr("back"), Action::AccountBack));
            out
        }
        Step::Code { .. } => vec![
            (tr("open"), Action::OpenLink),
            (tr("copy"), Action::CopyCode),
            (tr("cancel"), Action::CancelSignIn),
        ],
        Step::Talking(_) => vec![(tr("cancel"), Action::CancelSignIn)],
        Step::Failed(_) => vec![
            literal("重试", Action::Retry),
            (tr("setup.import"), Action::Pick),
        ],
        #[cfg(target_os = "android")]
        Step::ModsFailed { mods, .. } if !mods.is_empty() => vec![
            (
                format!("关闭 {} 并开始", mods.join(", ")),
                Action::TurnOffFailing,
            ),
            literal("不使用原生模组启动", Action::WithoutNativeMods),
        ],
        #[cfg(target_os = "android")]
        Step::ModsFailed { .. } => vec![literal(
            "不使用原生模组启动",
            Action::WithoutNativeMods,
        )],
        Step::SignInFailed(_) if !accounts::OFFLINE => vec![
            literal("重试", Action::Retry),
            (tr("back"), Action::AccountBack),
        ],
        Step::SignInFailed(_) => vec![
            literal("重试", Action::Retry),
            (tr("back"), Action::AccountBack),
            (tr("setup.offline_title"), Action::Offline),
        ],
        step if waiting(step) => vec![
            literal("去钓会儿鱼", Action::Fish),
            literal("设置", Action::Settings),
        ],
        _ => Vec::new(),
    }
}
/// 把准备/下载/加载失败里的常见英文错误换成中文（保留具体细节与未知内容）。
fn readable_failure(e: &str) -> String {
    // 已带中文前缀的加载失败：翻译其中可能出现的英文片段与原因。
    if let Some(rest) = e.strip_prefix("已准备的游戏文件加载失败：") {
        return format!("已准备的游戏文件加载失败：{}", readable_failure(rest));
    }
    // 带动态版本号的版本文件错误先整句处理。
    if let Some((ver, key)) = e
        .strip_prefix("The ")
        .and_then(|s| s.split_once(" version file lists no "))
        .and_then(|(ver, rest)| rest.strip_suffix(" download.").map(|key| (ver, key)))
    {
        let key = match key {
            "client" => "客户端",
            "server" => "服务端",
            other => other,
        };
        return format!("{ver} 版本文件没有列出{key}下载项。");
    }
    if let Some(ver) = e
        .strip_prefix("The ")
        .and_then(|s| s.strip_suffix(" version file is not valid JSON."))
    {
        return format!("{ver} 版本文件不是有效的 JSON。");
    }
    if let Some(ver) = e
        .strip_prefix("The ")
        .and_then(|s| s.strip_suffix(" version file lists no asset index."))
    {
        return format!("{ver} 版本文件没有列出资源索引。");
    }
    if let Some((ver, hint)) = e
        .strip_prefix("No ")
        .and_then(|s| s.split_once(" server jar. "))
    {
        return format!("找不到 {ver} 服务端 jar。{hint}");
    }
    let mut out = e.to_owned();
    for (en, zh) in [
        // 准备流程（preparer.rs / java.rs / preparer_install.rs）
        ("The Java runtime's archive is damaged: ", "Java 运行时压缩包损坏："),
        ("The Java runtime's archive names ", "Java 运行时压缩包条目异常："),
        ("No Java runtime is available for this architecture.", "此设备架构没有可用的 Java 运行时。"),
        ("The game files are not all there: download them again.", "游戏文件不完整：请重新下载。"),
        ("Starling cannot find its own files.", "找不到 Starling 自身的文件。"),
        (
            "The app's exporter bundle is missing, outdated or damaged. Install the current APK again.",
            "应用自带的导出工具缺失、过旧或损坏：请重新安装当前 APK。",
        ),
        (
            "Starling's preparer is missing from the app: install it again.",
            "应用里缺少准备工具：请重新安装当前 APK。",
        ),
        ("The app's archive names ", "应用压缩包里有异常路径："),
        ("Prepared resources are incomplete: ", "准备好的资源不完整："),
        ("the game files were not prepared: ", "游戏文件准备失败："),
        ("the game files were not fetched: ", "游戏文件下载失败："),
        ("The game files could not be fetched: ", "游戏文件下载失败："),
        ("Cannot refresh preparer sources: ", "无法更新准备工具源码："),
        ("Cannot restore previous resources: ", "无法恢复之前的资源："),
        ("Cannot preserve previous resources: ", "无法保留之前的资源："),
        ("Cannot retire previous resource backup: ", "无法清理旧的资源备份："),
        ("Resource folder has no parent", "资源目录没有上级目录"),
        ("Resource folder has no name", "资源目录没有名字"),
        ("GitHub refused ", "GitHub 拒绝访问："),
        ("the Java runtime", "Java 运行时"),
        ("Stopped.", "已停止。"),
        // 下载（files.rs / accounts.rs）
        ("The asset index is not valid JSON.", "资源索引不是有效的 JSON。"),
        ("The download was cancelled.", "已取消下载。"),
        ("Could not download ", "无法下载 "),
        ("Could not reach ", "无法连接 "),
        ("dns failed: resolve dns name ", "域名解析失败：解析域名 "),
        ("dns error: ", "域名解析失败："),
        ("failed to lookup address information: ", ""),
        ("No address associated with hostname", "无对应主机地址"),
        ("No address associate", "无对应主机地址"),
        ("resolve dns name ", "解析域名 "),
        ("connection failed: ", "连接失败："),
        ("connection refused", "连接被拒绝"),
        ("connection reset by peer", "连接被重置"),
        ("tcp connect error: ", "TCP 连接失败："),
        ("tcp connect error", "TCP 连接失败"),
        ("operation timed out", "操作超时"),
        (" Check your internet connection.", " 请检查网络连接。"),
        ("Mojang's server refused ", "Mojang 服务器拒绝访问："),
        ("The download of ", "下载 "),
        (" was cut off.", " 被中断。"),
        (" is not the file Mojang lists (its hash differs).", " 与 Mojang 列出的文件不一致（哈希不同）。"),
        ("the 26.3 version file", "26.3 版本文件"),
        ("the asset index", "资源索引"),
        // 账号（lib.rs）
        ("Could not check which games this account owns.", "无法检查此账号拥有的游戏。"),
        ("Could not read the Minecraft profile.", "无法读取 Minecraft 档案。"),
        ("Could not save your choice. Tap again to retry. ", "无法保存你的选择，请再点一次重试。"),
        // 准备工具（sunrise-prepare）
        ("Bundled artifact checksum mismatch: ", "内置文件校验不匹配："),
        ("Manifest checksum changed; prepare again with --prepare", "清单校验值变了：请重新准备。"),
        ("Manifest version differs from the lock", "清单版本与锁定文件不一致。"),
        ("Manifest Java version does not match lock file", "清单 Java 版本与锁定文件不一致。"),
        ("client artifact checksum changed; prepare again with --prepare", "客户端文件校验值变了：请重新准备。"),
        ("server artifact checksum changed; prepare again with --prepare", "服务端文件校验值变了：请重新准备。"),
        ("Dependency checksum changed: ", "依赖文件校验值变了："),
        ("Client dependency checksum changed: ", "客户端依赖校验值变了："),
        ("The version JSON has no libraries", "版本 JSON 里没有库列表。"),
        ("The version JSON has no id", "版本 JSON 里没有 id。"),
        ("research-lock.json has no ", "research-lock.json 缺少 "),
        ("Unsafe bundled path: ", "内置路径不安全："),
        ("Unsafe library path", "库路径不安全"),
        ("Unsafe client library path", "客户端库路径不安全"),
        ("Unsafe version identifier in lock file", "锁定文件里的版本标识不安全"),
        ("Malformed line in ", "文件内容格式错误："),
        ("Non-Sunrise class in exporter bundle: ", "导出工具包里有非 Sunrise 的类："),
        ("version.json has no world_version", "version.json 缺少 world_version"),
        ("Reference block tags disagree", "参考方块标签不一致"),
        ("Reference damage resources disagree", "参考伤害资源不一致"),
        ("Reference worldgen resources are missing: ", "缺少世界生成参考资源："),
        ("Reference worldgen resources disagree: ", "世界生成参考资源不一致："),
        ("Expected one bundled server matching the pinned version", "内置服务端与锁定版本不匹配"),
        ("Unexpected server bundle", "意外的服务端包"),
        ("Inner server artifact checksum changed", "内层服务端文件校验值变了"),
        // 游戏加载
        ("the world's renderer panicked: ", "世界渲染器崩溃："),
        ("wgpu error: Out of Memory", "wgpu 错误：内存/显存不足"),
    ] {
        out = out.replace(en, zh);
    }
    // 常见系统/网络错误片段（可能嵌在路径后面）。
    for (en, zh) in [
        ("io error: ", "读写错误："),
        ("No space left on device (os error 28)", "设备存储空间不足"),
        ("No space left on device", "设备存储空间不足"),
        ("No such file or directory (os error 2)", "文件或目录不存在"),
        ("No such file or directory", "文件或目录不存在"),
        ("Permission denied (os error 13)", "没有访问权限"),
        ("Permission denied", "没有访问权限"),
        ("Read-only file system", "文件系统为只读"),
        ("Input/output error", "读写错误"),
        ("Device or resource busy", "设备或资源忙"),
        ("Connection refused", "连接被拒绝"),
        ("Connection reset by peer", "连接被重置"),
        ("Network is unreachable", "网络不可用"),
        ("No route to host", "无法连接到主机"),
        ("timed out", "连接超时"),
        ("dns error", "域名解析失败"),
    ] {
        out = out.replace(en, zh);
    }
    out
}

fn tr(key: &str) -> String {
    sunrise_client::lang::get(&format!("starling.account.{key}"))
}

/// Words of `text` in lines no wider than `max` dp; a word wider than that (a path) is cut where
/// it reaches the edge.
fn wrap(ui: &Ui<'_>, size: f32, text: &str, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut words = Vec::new();
        for word in paragraph.split(' ') {
            let mut piece = String::new();
            for ch in word.chars() {
                piece.push(ch);
                if piece.chars().count() > 1 && ui.measure(Face::Regular, size, &piece) > max {
                    piece.pop();
                    words.push(std::mem::replace(&mut piece, ch.to_string()));
                }
            }
            words.push(piece);
        }
        for word in &words {
            let next = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && ui.measure(Face::Regular, size, &next) > max {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            } else {
                line = next;
            }
        }
        lines.push(line);
    }
    lines
}

impl Loading {
    /// Every frame on the setup: a saved sign-in renewed, the download after a sign-in, the
    /// preparing once the files are there, and the game loaded once they are prepared.
    pub(super) fn poll_setup(&mut self) {
        self.setup.fishing.update(Instant::now());
        if self.setup.form.as_mut().is_some_and(Form::poll) {
            self.setup_action(Action::SubmitForm);
        }
        if self.setup.offline_saved && matches!(accounts::state(), State::OfflineProfile(_)) {
            self.setup.offline_saved = false;
            accounts::download_files();
        }
        // The fishing's sounds, on an output of its own: the game's sounds are not there yet.
        if self.audio.is_none() && self.setup.pond.get().is_some() {
            let mut audio = Audio::with_registry(
                &sunrise_assets::resource_source::ResourceSource::directory(
                    self.vanilla_root.clone(),
                ),
                Default::default(),
            );
            audio.master = self.settings.master_volume as f32;
            self.audio = Some(audio);
        }
        for sound in self.setup.fishing.take_sounds() {
            if let Some(audio) = &mut self.audio {
                audio.play_samples(sound.samples(), fishing::RATE, 0.3);
            }
        }
        if !self.setup.resumed {
            self.setup.resumed = true;
            accounts::resume();
        }
        // The menus in the skin the app carries: their own resources are what is missing.
        if !self.setup.skinned {
            self.setup.skinned = true;
            self.setup.skin = std::thread::Builder::new()
                .name("setup-skin".into())
                .spawn(|| {
                    let root = preparer::skin()?;
                    let source =
                        sunrise_assets::resource_source::ResourceSource::directory(root.clone());
                    // Within the GPU's side, which the atlas waits for (`atlas_limit`).
                    let limit = sunrise_client::hud::MAX_ATLAS_SIZE;
                    let ui = UiResources::load_with_limit(&source, &root, limit)
                        .map_err(|e| e.to_string());
                    Some((root, ui, source))
                })
                .inspect_err(|e| log::warn!("Sunrise: the setup's skin did not start: {e}"))
                .ok();
        }
        if self.setup.skin.as_ref().is_some_and(|h| h.is_finished())
            && let Some(handle) = self.setup.skin.take()
        {
            match handle.join() {
                Ok(Some((root, Ok(gui), source))) => self.set_ui(gui, root, source),
                Ok(Some((_, Err(e), _))) => {
                    log::warn!("Sunrise: the setup's skin did not load: {e}")
                }
                Ok(None) => {}
                Err(_) => log::warn!("Sunrise: the setup's skin load panicked"),
            }
        }
        if preparer::stage() == Stage::Done {
            self.setup.prepared = true;
            preparer::clear();
            // The game opens its sound output with the sounds just prepared.
            self.audio = None;
            match self.retry() {
                Ok(()) => self.setup.starting = true,
                Err(e) => self.failure = Some(e.to_string()),
            }
            return;
        }
        if preparer::running() {
            return;
        }
        match (accounts::files(), accounts::state()) {
            (Files::Ready, _) if preparer::stage() == Stage::Idle && !self.setup.prepared => {
                preparer::start(self.vanilla_root.clone());
            }
            (Files::Missing, State::SignedIn(_))
                if !self.setup.cancelled && self.setup.form.is_none() =>
            {
                accounts::download_files()
            }
            _ => {}
        }
    }

    pub(super) fn draw_setup(&self, batch: &mut HudBatch, failure: &str) {
        let atlas = match &self.gui {
            Some(gui) => &gui.atlas,
            None if self.setup.onboarding_pending() => &self.boot,
            None => {
                // The boot screen holds the window while the setup skin loads.
                let logs = sunrise_client::logging::recent_lines();
                sunrise_client::ui_theme::draw_boot(&self.boot, batch, &logs);
                return;
            }
        };
        let resources = self.vanilla_root.join("sunrise-resources.json").is_file();
        let step = step(&self.setup, failure, resources);
        let (title, body, note) = texts(&step);
        // 0.9.0（Horizon）旧资源升级上来：别显示 “No such file or directory” 这种原始错误，
        // 直接说明需要重新准备一次、已有资源会复用。
        let legacy = preparer::legacy_resources(&self.vanilla_root);
        let note = if legacy && matches!(step, Step::Start) {
            Some(
                "检测到旧版（0.9.0）游戏文件：升级后需要重新准备一次；已下载的资源会复用，不会全部重新下载。点「离线游玩」或登录后自动开始。"
                    .to_owned(),
            )
        } else {
            note
        };
        let mut ui = Ui::new(atlas, batch, (-1.0, -1.0));
        let (w, h) = (ui.w, ui.h);
        if let Some(form) = &self.setup.form {
            ui.fill(0., 0., w, h, color::bg());
            let mut drawn = [None; 16];
            #[cfg(target_os = "android")]
            let available_h =
                (h - sunrise_client::android::ime_height() as f32 / ui.density).max(320.);
            #[cfg(not(target_os = "android"))]
            let available_h = h;
            form.draw(&mut ui, &mut drawn, available_h);
            let rect = [(w - 160.).max(16.), 8., 144., 32.];
            ui.rounded(rect[0], rect[1], rect[2], rect[3], 8., color::raised());
            ui.text_centered(
                Face::Semibold,
                13.,
                rect[0] + 72.,
                rect[1] + 8.,
                color::text(),
                &sunrise_client::lang::get("starling.diagnostics.title"),
            );
            drawn[15] = Some((rect, Action::Diagnostics));
            ui.finish();
            self.setup.buttons.set(drawn);
            self.setup.pond.set(None);
            return;
        }
        let now = Instant::now();
        let pond = (waiting(&step) && self.setup.fishing_open).then_some([0.0, 0.0, w, h]);
        if pond.is_some() {
            self.setup.fishing.draw_water(&mut ui, w, h, now);
        } else {
            ui.fill(0.0, 0.0, w, h, color::bg());
        }
        // Out fishing, the card only says how far it is; Back is in the corner.
        let actions = if pond.is_some() {
            Vec::new()
        } else {
            buttons(&step)
        };
        // Wider for three buttons, so "用 Microsoft 账号登录" fits in a third.
        let three = actions.len() >= 3;
        let card_w = (w - 48.0).min(if three { 660.0 } else { 520.0 });
        let pad = 24.0;
        let inner = card_w - 2.0 * pad;
        let mut lines = wrap(&ui, 14.0, &body, inner);
        if lines.len() > 9 {
            lines.truncate(8);
            lines.push("...".into());
        }
        let note = note.map(|n| wrap(&ui, 12.0, &n, inner));
        let code = match &step {
            Step::Code { code, .. } => Some(code.clone()),
            _ => None,
        };
        let bar = fraction(&step);
        let button_h = 40.0;
        let mut card_h = pad + 26.0 + 12.0 + lines.len() as f32 * 21.0;
        if code.is_some() {
            card_h += 52.0;
        }
        if bar.is_some() {
            card_h += 22.0;
        }
        if let Some(note) = &note {
            card_h += 8.0 + note.len() as f32 * 18.0;
        }
        if !actions.is_empty() {
            let columns = if actions.len() > 3 { 2 } else { actions.len().max(1) };
            let rows = actions.len().div_ceil(columns);
            card_h += 22.0 + button_h + (rows.saturating_sub(1)) as f32 * (button_h + 12.);
        }
        card_h += pad;
        // With a wait to pass, the card goes up, over the water.
        let (x, y) = if pond.is_some() {
            ((w - card_w) / 2.0, 16.0)
        } else {
            ((w - card_w) / 2.0, ((h - card_h) / 2.0).max(8.0))
        };
        let card = if pond.is_some() {
            color::with_alpha(color::bg(), 0.88)
        } else {
            color::bg()
        };
        ui.rounded(x, y, card_w, card_h, 14.0, card);
        ui.border(x, y, card_w, card_h, 14.0, color::border());
        ui.text(Face::Semibold, 18.0, x + pad, y + pad, color::text(), title);
        let mut ty = y + pad + 26.0 + 12.0;
        for line in &lines {
            ui.text(Face::Regular, 14.0, x + pad, ty, color::MUTED, line);
            ty += 21.0;
        }
        if let Some(code) = &code {
            ui.text_centered(
                Face::Semibold,
                30.0,
                x + card_w / 2.0,
                ty + 8.0,
                color::text(),
                code,
            );
            ty += 52.0;
        }
        if let Some(done) = bar {
            ty += 6.0;
            ui.rounded(x + pad, ty, inner, 8.0, 4.0, color::raised());
            ui.rounded(
                x + pad,
                ty,
                inner * done.clamp(0.0, 1.0),
                8.0,
                4.0,
                color::ACCENT,
            );
            ty += 16.0;
        }
        if let Some(note) = &note {
            ty += 8.0;
            for line in note {
                ui.text(Face::Regular, 12.0, x + pad, ty, color::MUTED, line);
                ty += 18.0;
            }
        }
        let mut drawn = [None; 16];
        let shown: Vec<_> = actions.iter().take(14).collect();
        if !shown.is_empty() {
            let columns = if shown.len() > 3 { 2 } else { shown.len().max(1) };
            let rows = shown.len().div_ceil(columns);
            let by = y + card_h
                - pad
                - button_h
                - (rows.saturating_sub(1)) as f32 * (button_h + 12.);
            let bw = (inner - 12.0 * (columns - 1) as f32) / columns as f32;
            for (i, (text, action)) in shown.iter().enumerate() {
                // The first is the main one, on the right.
                let row = i / columns;
                let solo = columns == 2 && shown.len() % 2 == 1 && i + 1 == shown.len();
                let (bx, bw_here) = if solo {
                    // 落单的最后一个按钮：独占一行、水平居中。
                    (x + pad, inner)
                } else {
                    (
                        x + card_w - pad - bw - (bw + 12.0) * (i % columns) as f32,
                        bw,
                    )
                };
                let rect = [bx, by + row as f32 * (button_h + 12.), bw_here, button_h];
                let primary = match (&step, action) {
                    #[cfg(target_os = "android")]
                    (Step::StartupScreen { directly, .. }, Action::FinishOnboarding(choice)) => {
                        directly == choice
                    }
                    _ => i == 0,
                };
                let (fill, ink) = if primary {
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
                drawn[i] = Some((rect, *action));
            }
        }
        // Why the game could not start, small, under the card: for a report. Not on a first start,
        // where the game files are simply not there yet. 旧版资源升级上来时改显示中文说明。
        if matches!(step, Step::Start) && self.vanilla_root.exists() && !legacy {
            let failure = readable_failure(failure);
            for (i, line) in wrap(&ui, 11.0, &failure, card_w).iter().take(2).enumerate() {
                let ly = y + card_h + 14.0 + i as f32 * 15.0;
                ui.text(
                    Face::Regular,
                    11.0,
                    x,
                    ly,
                    color::with_alpha(color::MUTED, 0.6),
                    line,
                );
            }
        }
        if pond.is_some() {
            self.setup.fishing.draw(&mut ui, w, h, h - 58.0, now);
            let rect = [16.0, 16.0, 92.0, 36.0];
            ui.rounded(
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                18.0,
                color::with_alpha(color::bg(), 0.88),
            );
            ui.text_centered(
                Face::Semibold,
                15.0,
                rect[0] + rect[2] / 2.0,
                rect[1] + 9.0,
                color::text(),
                "返回",
            );
            drawn[0] = Some((rect, Action::Back));
        }
        // Reports must be reachable even before sign-in or resource preparation.
        let rect = [(w - 160.0).max(16.0), 16.0, 144.0, 36.0];
        ui.rounded(rect[0], rect[1], rect[2], rect[3], 10.0, color::raised());
        ui.text_centered(
            Face::Semibold,
            15.0,
            rect[0] + rect[2] / 2.0,
            rect[1] + 8.0,
            color::text(),
            &sunrise_client::lang::get("starling.diagnostics.title"),
        );
        drawn[15] = Some((rect, Action::Diagnostics));
        ui.finish();
        self.setup.buttons.set(drawn);
        // Fishing under the card: the card itself takes no cast.
        let below = y + card_h + 8.0;
        self.setup
            .pond
            .set(pond.map(|_| [0.0, below, w, h - below]));
        // The inbox's banner over it all, since the setup polls the inbox too: what its file
        // picker, or Horizon Android's folder, added.
        self.imports.draw(atlas, batch);
    }

    pub(super) fn setup_key_event(&mut self, event: &winit::event::KeyEvent) -> bool {
        use winit::keyboard::{KeyCode, PhysicalKey};
        let PhysicalKey::Code(key) = event.physical_key else {
            return self.setup.form.is_some();
        };
        if event.state != winit::event::ElementState::Pressed {
            self.setup.held.remove(&key);
            return self.setup.form.is_some();
        }
        self.setup.held.insert(key);
        if self.setup.form.is_some() {
            match key {
                KeyCode::Escape => self.setup_action(Action::AccountBack),
                KeyCode::Enter | KeyCode::NumpadEnter => self.setup_action(Action::SubmitForm),
                _ => {
                    let ctrl = self.setup.held.contains(&KeyCode::ControlLeft)
                        || self.setup.held.contains(&KeyCode::ControlRight);
                    let shift = self.setup.held.contains(&KeyCode::ShiftLeft)
                        || self.setup.held.contains(&KeyCode::ShiftRight);
                    self.setup
                        .form
                        .as_mut()
                        .unwrap()
                        .key(key, event.text.as_deref(), ctrl, shift);
                }
            }
            return true;
        }
        if key == KeyCode::Escape
            && matches!(
                accounts::state(),
                State::Starting | State::Progress(_) | State::Code { .. }
            )
        {
            self.setup_action(Action::CancelSignIn);
            return true;
        }
        false
    }

    /// 安装卡片（账号选择/下载/钓鱼按钮）是否正显示：供加载页把触摸交给 setup_touch。
    pub(in crate::game) fn setup_buttons_shown(&self) -> bool {
        self.setup.buttons.get().iter().flatten().next().is_some()
    }

    /// A finger lifted on a button acts.
    pub(super) fn setup_touch(&mut self, touch: &Touch) {
        let Some(window) = &self.window else { return };
        let size = window.inner_size();
        let density = setup_density(size.width, size.height);
        let p = [
            touch.location.x as f32 / density,
            touch.location.y as f32 / density,
        ];
        let inside = |r: [f32; 4]| {
            p[0] >= r[0] && p[0] <= r[0] + r[2] && p[1] >= r[1] && p[1] <= r[1] + r[3]
        };
        let on_button = self
            .setup
            .buttons
            .get()
            .into_iter()
            .flatten()
            .any(|(r, _)| inside(r));
        // The water: a finger down casts, lifted it reels in.
        match touch.phase {
            TouchPhase::Started if !on_button && self.setup.pond.get().is_some_and(inside) => {
                self.setup.fishing.press(Instant::now(), p);
                return;
            }
            TouchPhase::Ended | TouchPhase::Cancelled => self.setup.fishing.release(Instant::now()),
            _ => {}
        }
        if touch.phase != TouchPhase::Ended {
            return;
        }
        if touch.phase == TouchPhase::Ended
            && !on_button
            && let Some(form) = &mut self.setup.form
        {
            if let Some(i) = form
                .rects
                .get()
                .iter()
                .position(|r| r[2] > 0. && inside(*r))
            {
                form.focus(i);
            } else {
                form.hide();
            }
            return;
        }
        self.setup_action_at(&inside);
    }

    fn setup_action_at(&mut self, inside: &impl Fn([f32; 4]) -> bool) {
        let hit = self
            .setup
            .buttons
            .get()
            .into_iter()
            .flatten()
            .find(|(r, _)| inside(*r));
        let Some((_, action)) = hit else { return };
        self.setup_action(action);
    }
    fn setup_action(&mut self, action: Action) {
        match action {
            #[cfg(target_os = "android")]
            Action::FinishOnboarding(directly) => self.finish_onboarding(directly),
            Action::LittleSkinSignIn => {
                // 之前可能有微软/Ely 的登录还在飞，先取消，避免它把状态顶成“获取微软代码”。
                accounts::cancel();
                self.setup.provider = Some(Kind::LittleSkin);
                self.setup.offline_saved = false;
                self.setup.dismiss_signin_error = true;
                self.setup.cancelled = true;
                self.setup.form = Some(Form::new(Kind::LittleSkin));
            }
            Action::Ely => {
                self.setup.provider = Some(Kind::Ely);
                self.setup.dismiss_signin_error = true;
                self.setup.cancelled = true;
                self.setup.form = Some(Form::new(Kind::Ely));
            }
            Action::SubmitForm => {
                if let Some(form) = &mut self.setup.form {
                    let kind = form.kind;
                    if form.submit() {
                        self.setup.form = None;
                        self.setup.dismiss_signin_error = false;
                        self.setup.cancelled = false;
                        self.setup.provider = Some(kind);
                        self.setup.offline_saved = kind == Kind::Offline;
                    }
                }
            }
            Action::ChooseProfile(i) => {
                if let State::Choosing(profiles) = accounts::state()
                    && let Some(profile) = profiles.get(i)
                {
                    self.setup.form = None;
                    self.setup.provider = Some(Kind::LittleSkin);
                    self.setup.cancelled = false;
                    self.setup.dismiss_signin_error = false;
                    accounts::choose_littleskin(profile.uuid.clone());
                }
            }
            Action::AccountBack => {
                self.setup.form = None;
                self.setup.dismiss_signin_error = true;
                self.setup.offline_asked = false;
                self.setup.cancelled = true;
                // 清掉提供方：否则回来的重试逻辑会默认去启动微软登录。
                self.setup.provider = None;
                accounts::cancel();
            }
            Action::Reveal => {
                if let Some(form) = &mut self.setup.form {
                    form.reveal();
                }
            }
            Action::Register => {
                let _ = sunrise_client::platform::open_link("https://account.ely.by/register");
            }
            Action::CancelSignIn => {
                accounts::cancel();
                self.setup.cancelled = true;
                self.setup.dismiss_signin_error = true;
            }
            #[cfg(target_os = "android")]
            Action::Folder => match folder_offer(&self.setup) {
                Some(super::files_offer::Stage::Restart) => {
                    super::files_offer::restart_moving_files()
                }
                _ => {
                    crate::android::open_file_access_settings();
                    self.setup.folder_asked = true;
                }
            },
            #[cfg(target_os = "android")]
            Action::FolderLater => {
                // Not now: as on the title screen, not offered again (Later, once allowed: the
                // next start moves the files anyway).
                if folder_offer(&self.setup) != Some(super::files_offer::Stage::Restart) {
                    let _ = std::fs::write(super::files_offer::declined(), b"");
                }
                self.setup.folder_later = true;
            }
            #[cfg(target_os = "android")]
            Action::Sunrise => {
                if crate::android::import_sunrise_android() {
                    self.setup.sunrise_picked = true;
                } else {
                    log::warn!("Sunrise: no folder picker for Horizon Android's files");
                }
            }
            #[cfg(target_os = "android")]
            Action::SunriseDone => {
                // Brought over or skipped, it is answered: the title doesn't ask on every start.
                let _ = std::fs::write(sunrise_answered(), b"");
                SUNRISE_LATER.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Action::SignIn => {
                self.setup.form = None;
                self.setup.provider = None;
                self.setup.dismiss_signin_error = false;
                self.setup.cancelled = false;
                self.setup.offline_asked = false;
                accounts::sign_in();
            }
            Action::Offline => self.setup.offline_asked = true,
            Action::PlayOffline => {
                self.setup.offline_asked = false;
                // The name the player already has (an offline profile, an account, the
                // launcher's) is in the field: one tap, not a second sign-in.
                let known = match accounts::state() {
                    State::OfflineProfile(name) => name,
                    State::SignedIn(account) => account.name,
                    // The launcher's name: on Android, where the launcher is.
                    #[cfg(target_os = "android")]
                    _ => {
                        crate::ha_launcher::catalog::Config::load(
                            &crate::ha_launcher::backend::data_dir(),
                        )
                        .name
                    }
                    #[cfg(not(target_os = "android"))]
                    _ => String::new(),
                };
                self.setup.form = Some(Form::new(Kind::Offline).with_first(known.trim()));
                self.setup.provider = Some(Kind::Offline);
            }
            Action::NotOffline => self.setup.offline_asked = false,
            Action::OpenLink => {
                if let State::Code { link, .. } = accounts::state()
                    && !sunrise_client::platform::open_link(&link).unwrap_or(false)
                {
                    log::warn!("Sunrise: no browser opened {link}");
                }
            }
            Action::CopyCode => {
                if let State::Code { code, .. } = accounts::state() {
                    let _ = sunrise_client::platform::clipboard_set(&code);
                }
            }
            #[cfg(target_os = "android")]
            Action::TurnOffFailing => {
                let mods = crate::game::client_side::native_builds::native_mods_failing(
                    self.failure.as_deref().unwrap_or(""),
                );
                crate::game::client_side::native_builds::turn_off_native_mods(
                    &mods,
                    &format!(
                        "{} 导致游戏无法加载，现已暂时停用，其他模组可正常游玩。请更新它，或修好后再重新启用。",
                        mods.join(", ")
                    ),
                );
                crate::android::restart_app_saying("正在带着其他模组启动…");
            }
            #[cfg(target_os = "android")]
            Action::WithoutNativeMods => {
                crate::game::client_side::native_builds::native_libs_set_aside(
                    "原生模组导致游戏无法加载，本次已不使用它们启动。请关闭或更新下方指出的模组，然后重新编译。",
                );
                crate::android::restart_app_saying("正在不使用原生模组启动…");
            }
            Action::Pick => {
                if !sunrise_client::platform::pick_file() {
                    log::warn!("Sunrise: no file picker to import resources with");
                }
            }
            Action::Fish => self.setup.fishing_open = true,
            Action::Back => {
                self.setup.fishing.release(Instant::now());
                self.setup.fishing_open = false;
            }
            Action::Settings => self.open_menu_options(sunrise_client::options_ui::Page::Main),
            Action::Diagnostics => {
                if let Some(form) = &mut self.setup.form {
                    form.hide();
                }
                #[cfg(target_os = "android")]
                crate::android::open_recovery();
                #[cfg(not(target_os = "android"))]
                self.open_menu_options(sunrise_client::options_ui::Page::Diagnostics);
            }
            Action::Retry => {
                // 已登录/离线档案正常时，重试的是“准备”或“下载”：直接重来。
                // 否则准备失败后点重试会被当成离线登录重试，回到名字表单，下载完也不会再准备。
                if matches!(
                    accounts::state(),
                    State::Offline | State::OfflineProfile(_) | State::SignedIn(_)
                ) {
                    match (preparer::stage(), accounts::files()) {
                        (Stage::Failed(_) | Stage::Idle, Files::Ready) => {
                            preparer::start(self.vanilla_root.clone());
                            return;
                        }
                        (_, Files::Failed(_)) => {
                            preparer::clear_failure();
                            accounts::download_files();
                            return;
                        }
                        _ => {}
                    }
                }
                let failure = match accounts::state() {
                    State::Failed(message) => message,
                    _ => String::new(),
                };
                // provider 可能已被清掉：皮肤站的错误码以 ygg 开头，据此判断。
                let from_skin_site = failure.contains("ygg") || failure.contains("LittleSkin");
                if from_skin_site && self.setup.provider != Some(Kind::LittleSkin) {
                    self.setup.provider = Some(Kind::LittleSkin);
                }
                // 登录失败后的“重试”要回到原来的登录方式，优先于文件准备相关的分支。
                match self.setup.provider {
                    Some(Kind::LittleSkin) => {
                        accounts::cancel();
                        self.setup.form = Some(Form::new(Kind::LittleSkin));
                        return;
                    }
                    Some(Kind::Ely) => {
                        self.setup_action(Action::Ely);
                        return;
                    }
                    Some(Kind::Offline) => {
                        self.setup.form = Some(Form::new(Kind::Offline));
                        return;
                    }
                    _ => {}
                }
                match (preparer::stage(), accounts::files()) {
                    (Stage::Failed(_) | Stage::Idle, Files::Ready) => {
                        preparer::start(self.vanilla_root.clone())
                    }
                    (_, Files::Failed(_)) => accounts::download_files(),
                    _ => self.setup_action(Action::SignIn),
                }
            }
        }
    }
}

#[cfg(test)]
mod account_tests {
    use super::*;
    #[test]
    fn first_start_offers_both_providers_offline_and_import_without_losing_diagnostics_slot() {
        let actions: Vec<_> = buttons(&Step::Start).into_iter().map(|(_, a)| a).collect();
        assert!(actions.contains(&Action::SignIn));
        assert!(actions.contains(&Action::Ely));
        assert!(actions.contains(&Action::Offline));
        assert!(actions.contains(&Action::Pick));
        assert_eq!(actions.len(), 4);
    }
    #[test]
    fn cancelled_setup_does_not_trap_a_saved_profile_in_talking() {
        let setup = Setup {
            cancelled: true,
            ..Default::default()
        };
        assert_eq!(
            account_step(&setup, State::OfflineProfile("本地".into())),
            Step::Start
        );
        let a = accounts::Account {
            provider: accounts::Provider::Ely,
            uuid: "0123456789abcdef0123456789abcdef".into(),
            name: "玩家".into(),
            skin: None,
            cape: None,
        };
        assert_eq!(account_step(&setup, State::SignedIn(a)), Step::Start);
    }
    #[test]
    fn setup_keeps_the_actual_provider_progress_and_error() {
        let setup = Setup {
            provider: Some(Kind::Ely),
            ..Default::default()
        };
        assert_eq!(
            account_step(&setup, State::Starting),
            Step::Talking(tr("ely_working"))
        );
        let error = account_step(
            &setup,
            State::Failed("starling.account.error.ely_otp_needed".into()),
        );
        assert!(matches!(error, Step::SignInFailed(_)));
        let actions = buttons(&error);
        assert!(actions.iter().any(|(_, a)| *a == Action::AccountBack));
        let stage = accounts::SignInStage::Ownership;
        assert_eq!(
            account_step(&Setup::default(), State::Progress(stage)),
            Step::Talking(sunrise_client::lang::get(stage.key()))
        );
    }
}

#[cfg(test)]
mod failure_tests {
    use super::readable_failure;
    #[test]
    fn known_prepare_errors_are_chinese() {
        let java = readable_failure(
            "The Java runtime's archive is damaged: io error: No space left on device (os error 28)",
        );
        assert_eq!(java, "Java 运行时压缩包损坏：读写错误：设备存储空间不足");
        let prepared = readable_failure("the game files were not prepared: No Java runtime is available for this architecture.");
        assert_eq!(prepared, "游戏文件准备失败：此设备架构没有可用的 Java 运行时。");
        let loader = readable_failure("已准备的游戏文件加载失败：No such file or directory (os error 2)");
        assert_eq!(loader, "已准备的游戏文件加载失败：文件或目录不存在");
        let panic = readable_failure("the world's renderer panicked: wgpu error: Out of Memory");
        assert_eq!(panic, "世界渲染器崩溃：wgpu 错误：内存/显存不足");
        let download = readable_failure("The download of the 26.3 version file was cut off.");
        assert_eq!(download, "下载 26.3 版本文件 被中断。");
        let version = readable_failure("The 26.3 version file lists no client download.");
        assert_eq!(version, "26.3 版本文件没有列出客户端下载项。");
        assert_eq!(readable_failure("已取消下载。"), "已取消下载。");
        let dns = readable_failure(
            "Could not download the 26.3 version file (dns failed: resolve dns name 'piston-meta.mojang.com:443': failed to lookup address information: No address associate...). Check your internet connection.",
        );
        assert_eq!(
            dns,
            "无法下载 26.3 版本文件 (域名解析失败：解析域名 'piston-meta.mojang.com:443': 无对应主机地址...). 请检查网络连接。"
        );
    }
}
