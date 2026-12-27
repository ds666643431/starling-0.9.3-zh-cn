//! The game files prepared on the device, where no computer does it (Android): once the sign-in
//! has fetched the official files (accounts.rs), the Java runtime (starling_account::java) and
//! the preparer's kit the app carries (`assets/prepare-kit.zip`, build_apk.py), then
//! sunrise-prepare over those files with the app's Java launchers. What it makes becomes the
//! game's resources folder; the runtime goes once it is done.
#[path = "preparer_install.rs"]
mod install;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

/// Where the preparing is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    /// Fetching the Java runtime: bytes so far, and in all.
    Java(u64, u64, Instant),
    /// Unpacking it.
    Unpacking,
    /// sunrise-prepare at work: its last line.
    Preparing(String),
    /// The resources are in place.
    Done,
    Failed(String),
}

fn shared() -> MutexGuard<'static, Stage> {
    static STAGE: OnceLock<Mutex<Stage>> = OnceLock::new();
    STAGE
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// 旧版（0.9.0 / Horizon 分支）准备的游戏文件：只有 `horizon-*` 清单，没有本版的
/// `sunrise-resources.json`（或已被挪成 `.stale` 等重新准备）。用于界面提示“需要重新准备”。
pub fn legacy_resources(resources: &Path) -> bool {
    !resources.join("sunrise-resources.json").is_file()
        && (resources.join("horizon-resources.json").is_file()
            || resources.join("horizon-prepare.json").is_file()
            || resources.join("sunrise-resources.json.stale").is_file())
}

/// Starling (#474): resources an older preparer made lack tables this game reads, and the game
/// stopped halfway through its load ("fluid_state_definitions Missing: re-run sunrise-prepare")
/// with no way back. Their manifest goes aside here, before the load: the load then stops as on a
/// first start, where Android's setup prepares the resources again. True when it went aside.
pub fn set_aside_stale(resources: &Path) -> bool {
    let manifest = resources.join("sunrise-resources.json");
    if !manifest.is_file() {
        // 0.9.0（Horizon）准备的旧资源：清单挪成 `.stale`，重新准备时 `download_reusing`
        // 会复用其中的资源（声音/语言/字体/全景/内置包），不必全部重新下载。
        let old_manifest = resources.join("horizon-resources.json");
        if old_manifest.is_file()
            && std::fs::rename(&old_manifest, resources.join("sunrise-resources.json.stale"))
                .is_ok()
        {
            let old_stamp = resources.join("horizon-prepare.json");
            if old_stamp.is_file() {
                let _ = std::fs::rename(&old_stamp, resources.join("horizon-prepare.json.stale"));
            }
            log::warn!(
                "Sunrise: 0.9.0 准备的旧版游戏文件：重新准备，并复用其中已下载的资源（不全部重下）"
            );
            return true;
        }
        return false;
    }
    let made_by = std::fs::read(resources.join(sunrise_prepare::STAMP))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|stamp| stamp["output_version"].as_i64());
    if made_by == Some(i64::from(sunrise_prepare::OUTPUT_VERSION)) {
        return false;
    }
    log::warn!(
        "Sunrise: the resources were prepared by output version {}, this game reads {}: preparing them again",
        made_by.map_or("unknown".into(), |v| v.to_string()),
        sunrise_prepare::OUTPUT_VERSION
    );
    std::fs::rename(&manifest, resources.join("sunrise-resources.json.stale")).is_ok()
}

/// 清掉上一次准备的失败（只有失败才清），让下载完成后能重新自动开始准备。
pub fn clear_failure() {
    let mut stage = shared();
    if matches!(*stage, Stage::Failed(_)) {
        *stage = Stage::Idle;
    }
}

/// Where the preparing is now.
pub fn stage() -> Stage {
    shared().clone()
}

/// Back to idle once what it made was taken (the game loads it).
pub fn clear() {
    let mut stage = shared();
    if *stage == Stage::Done {
        *stage = Stage::Idle;
    }
}

/// Whether it is under way.
pub fn running() -> bool {
    matches!(
        stage(),
        Stage::Java(..) | Stage::Unpacking | Stage::Preparing(_)
    )
}

/// The runtime, the kit and sunrise-prepare's work files: the app's own folder.
fn home() -> PathBuf {
    crate::logging::private_home().join("preparer")
}

/// Prepare the fetched files into `resources` (the folder the game reads), on a thread of its
/// own; `stage` follows it.
pub fn start(resources: PathBuf) {
    let Some(runtime) = starling_account::java::android_runtime(std::env::consts::ARCH) else {
        *shared() = Stage::Failed("On 32-bit x86, import prepared resources as a .starling file. An Android x86 Java 25 runtime is not available.".into());
        return;
    };
    let started = Instant::now();
    {
        let mut stage = shared();
        if matches!(
            *stage,
            Stage::Java(..) | Stage::Unpacking | Stage::Preparing(_)
        ) {
            return;
        }
        *stage = Stage::Java(0, runtime.size, started);
    }
    // Asked for now, while the game is in front: Android refuses it from the background. Without
    // it a player who left the app during the minutes this takes on a slow phone came back to a
    // closed game, to prepare from the start.
    let working = crate::accounts::KeepWorking::new("prepare", "Preparing the game files");
    let spawned = std::thread::Builder::new()
        .name("preparer".into())
        .spawn(move || {
            let _working = working;
            let result = run(&resources, started);
            *shared() = match result {
                Ok(()) => {
                    log::info!(
                        "Sunrise: the game files were prepared in {} s",
                        started.elapsed().as_secs()
                    );
                    Stage::Done
                }
                Err(e) => {
                    log::warn!("Sunrise: the game files were not prepared: {e}");
                    Stage::Failed(e)
                }
            };
        });
    if let Err(e) = spawned {
        *shared() = Stage::Failed(e.to_string());
    }
}

fn run(resources: &Path, started: Instant) -> Result<(), String> {
    let runtime = starling_account::java::android_runtime(std::env::consts::ARCH)
        .ok_or("No Java runtime is available for this architecture.")?;
    let server_jar = crate::accounts::server_jar()
        .ok_or("The game files are not all there: download them again.")?;
    let library = crate::platform::library_dir().ok_or("Starling cannot find its own files.")?;
    let home = home();
    let kit = home.join("kit");
    unpack_kit(&kit)?;
    if !sunrise_prepare::exporters::available(&kit) {
        return Err("The app's exporter bundle is missing, outdated or damaged. Install the current APK again.".into());
    }
    let jre = home.join("jre25");
    let bundled_jre = crate::platform::asset("jre25-android-arm64.tar.xz");
    starling_account::java::install(
        runtime,
        &jre,
        &|done, total| {
            *shared() = if done >= total {
                Stage::Unpacking
            } else {
                Stage::Java(done, total, started)
            };
        },
        &|| false,
        bundled_jre.as_deref(),
    )?;
    let temp = home.join("tmp");
    std::fs::create_dir_all(&temp).map_err(|e| format!("{}: {e}", temp.display()))?;
    let env = |path: &Path| path.display().to_string();
    sunrise_prepare::java::supply(sunrise_prepare::java::Supplied {
        java: library.join("libstarling_java.so"),
        javac: library.join("libstarling_javac.so"),
        env: vec![
            ("STARLING_JAVA_HOME".into(), env(&jre)),
            // The runtime's libraries need one another by name (libnio.so libnet.so): Android's
            // linker finds them on this path only. Not lib/server, libjvm.so's (loaded by its
            // path): with that on it the launcher runs the runtime's bin/java again, which an
            // app may not.
            (
                "LD_LIBRARY_PATH".into(),
                format!("{}:{}", env(&jre.join("lib")), env(&library)),
            ),
            ("JAVA_HOME".into(), env(&jre)),
            ("TMPDIR".into(), env(&temp)),
            (
                "JAVA_TOOL_OPTIONS".into(),
                format!("-Djava.io.tmpdir={}", env(&temp)),
            ),
        ],
    });
    if let Some(limit) = sunrise_prepare::java::max_heap_mib() {
        log::info!("Sunrise: 32-bit preparation Java heap limit: {limit} MiB");
    }
    *shared() = Stage::Preparing("Starting Java".into());
    let made = sunrise_prepare::prepare(
        &sunrise_prepare::Options {
            root: kit.clone(),
            import: true,
            minecraft_dir: Some(crate::accounts::files_root()),
            server_jar: Some(server_jar),
            java_home: None,
            inputs: Default::default(),
            output: None,
        },
        &|line| {
            log::info!("Sunrise: preparing: {line}");
            *shared() = Stage::Preparing(line.to_owned());
        },
    )?;
    // The sounds: `prepare` leaves them out (the desktop launcher copies them after it,
    // backend.rs). Without them the game plays, silent.
    copy_sounds(&kit)?;
    let missing = sunrise_prepare::check(&kit, &made)?;
    if !missing.is_empty() {
        return Err(format!(
            "Prepared resources are incomplete: {}",
            missing.join("; ")
        ));
    }
    install::activate(&made, resources)?;
    // Bedrock's touch buttons, from Mojang too, so the first game already has them.
    // 网络不可达时快速失败并继续（Starling 有自己的触控按钮）。
    let began = Instant::now();
    *shared() = Stage::Preparing("正在获取触控按钮贴图…".into());
    match crate::bedrock_touch::fetch_with(resources, |done, total| {
        *shared() = Stage::Preparing(format!("触控按钮贴图：{done}/{total}"));
    }) {
        Ok(n) if n > 0 => log::info!(
            "Sunrise: Bedrock's touch buttons fetched ({n} sprites) in {} ms",
            began.elapsed().as_millis()
        ),
        Ok(_) => {}
        Err(e) => log::info!(
            "Sunrise: Bedrock's touch buttons skipped after {} ms: {e}",
            began.elapsed().as_millis()
        ),
    }
    // Preparation replaces the resource directory. Fetch the original control
    // overlay afterwards so the first game, not just a restart, receives it.
    // 拉不到时只记日志、不中断安装：没有原版贴图也能用 Starling 自己的按钮玩。
    let began = Instant::now();
    *shared() = Stage::Preparing("正在获取控制贴图…".into());
    match crate::android_control_assets::fetch(resources, |done, total| {
        *shared() = Stage::Preparing(format!("控制贴图：{done}/{total}"));
    }) {
        Ok(()) => log::info!(
            "Sunrise: the original control textures fetched in {} ms",
            began.elapsed().as_millis()
        ),
        Err(e) => log::warn!(
            "Sunrise: the original control textures skipped after {} ms: {e}",
            began.elapsed().as_millis()
        ),
    }
    // Everything the game reads is in the resources now: the runtime and the work files go.
    for done in [&jre, &kit.join(".local"), &temp] {
        let _ = std::fs::remove_dir_all(done);
    }
    Ok(())
}

/// The fetched files' sounds into `kit`'s prepared folder (sunrise-prepare's `sounds`).
fn copy_sounds(kit: &Path) -> Result<(), String> {
    sunrise_prepare::sounds(kit, Some(&crate::accounts::files_root()), &|line| {
        log::info!("Sunrise: preparing: {line}");
        *shared() = Stage::Preparing(line.to_owned());
    })
    .map(drop)
}

/// Starling before 0.1.6 prepared the game without its sounds: once the fetched files are
/// there, they are added to the prepared `resources`, before the game reads its sounds.
pub fn complete_sounds(resources: &Path) {
    if !crate::platform::registered()
        || !resources.is_dir()
        || resources.join("assets/minecraft/sounds.json").is_file()
        || crate::accounts::files() != crate::accounts::Files::Ready
    {
        return;
    }
    match add_sounds(resources) {
        Ok(()) => log::info!(
            "Sunrise: the game's sounds were added to {}",
            resources.display()
        ),
        Err(e) => log::warn!("Sunrise: the game's sounds were not added: {e}"),
    }
}

/// Once the game has loaded the prepared `resources`, the official files they were prepared
/// from go (accounts::drop_files), on a thread of their own: thousands of files to delete. Not
/// while the resources lack their sounds, which `complete_sounds` still takes from them.
pub fn drop_downloads(resources: &Path) {
    let root = crate::accounts::files_root();
    if !crate::platform::registered()
        || !resources.join("assets/minecraft/sounds.json").is_file()
        || !(root.exists() || root.with_file_name("minecraft.dropped").exists())
    {
        return;
    }
    if let Err(e) = std::thread::Builder::new()
        .name("drop-downloads".into())
        .spawn(crate::accounts::drop_files)
    {
        log::warn!("Sunrise: the fetched game files stay: {e}");
    }
}

/// sunrise-prepare copies into the kit's prepared folder: a link to `resources` stands in for
/// it while it does.
#[cfg(unix)]
fn add_sounds(resources: &Path) -> Result<(), String> {
    let kit = home().join("kit");
    unpack_kit(&kit)?;
    let version = sunrise_prepare::artifacts::Lock::read(&kit)?.version;
    let target = kit.join(".local/sunrise-client").join(&version);
    // A link left by a stop midway, or the work of a preparation cut short.
    let _ = std::fs::remove_file(&target);
    let _ = std::fs::remove_dir_all(&target);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::os::unix::fs::symlink(resources, &target)
        .map_err(|e| format!("{}: {e}", target.display()))?;
    let copied = sunrise_prepare::sounds(&kit, Some(&crate::accounts::files_root()), &|line| {
        log::info!("Sunrise: adding the sounds: {line}")
    });
    let _ = std::fs::remove_file(&target);
    copied.map(drop)
}

#[cfg(not(unix))]
fn add_sounds(_: &Path) -> Result<(), String> {
    Err("only a phone's setup prepares on the device".into())
}

/// The low-budget skin the setup draws the game's menus with while their own resources are not
/// there (packaging/lowbudget, the APK's `assets/lowbudget.zip`): a resource folder, unpacked
/// into the app's own folder once for each skin the app carries.
pub fn skin() -> Option<PathBuf> {
    let bytes = crate::platform::asset("lowbudget.zip")?;
    let stamp = format!("{}-{:08x}", bytes.len(), crc32(&bytes));
    let dir = home().join("lowbudget");
    let marker = dir.join(".starling-skin");
    if std::fs::read_to_string(&marker).ok().as_deref() == Some(&stamp) {
        return Some(dir);
    }
    let _ = std::fs::remove_dir_all(&dir);
    match unpack(&bytes, &dir)
        .and_then(|()| std::fs::write(&marker, &stamp).map_err(|e| e.to_string()))
    {
        Ok(()) => Some(dir),
        Err(e) => {
            log::warn!("Sunrise: the setup's skin did not unpack: {e}");
            None
        }
    }
}

/// Starling Visuals, the shader pack the app carries (packaging/shaderpacks/starling-visuals, the
/// APK's `assets/StarlingVisuals.zip`), put in `shaderpacks/` of the game folder: again only when
/// the app carries another one than it put there last, so a pack the player deleted stays deleted
/// until an update brings a new one. Each folder keeps its own mark: a profile (`profiles/
/// profile-N`) is a game folder of its own, and one mark for the app put the pack only in the
/// first folder that started.
pub fn put_shader_pack(game_folder: &Path) {
    let Some(bytes) = crate::platform::asset("StarlingVisuals.zip") else {
        return;
    };
    let stamp = format!("{}-{:08x}", bytes.len(), crc32(&bytes));
    let marker = game_folder.join(".starling-visuals");
    if std::fs::read_to_string(&marker).ok().as_deref() == Some(&stamp) {
        return;
    }
    let dir = game_folder.join("shaderpacks");
    match std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join("StarlingVisuals.zip"), &bytes))
        .and_then(|()| std::fs::write(&marker, &stamp))
    {
        Ok(()) => log::info!("Sunrise: Starling Visuals put in {}", dir.display()),
        Err(e) => log::warn!(
            "Sunrise: Starling Visuals could not be put in {}: {e}",
            dir.display()
        ),
    }
}

/// The std the wasm mods linked against, which earlier versions put in the app's own files: gone
/// with the wasm mods (Starling runs none since 2026-11-20).
pub fn remove_wasm_std() {
    let _ = std::fs::remove_file(crate::logging::private_home().join("sunrise-wasm-std.wasm"));
}

/// CRC-32 (IEEE), to tell one skin from the next.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The kit the app carries, over `dir` (its sources replaced, sunrise-prepare's work kept).
fn unpack_kit(dir: &Path) -> Result<(), String> {
    let bytes = crate::platform::asset("prepare-kit.zip")
        .ok_or("Starling's preparer is missing from the app: install it again.")?;
    install::reset_kit_sources(dir)?;
    unpack(&bytes, dir)
}

/// A zip the app carries over `dir`, its entries kept inside it.
fn unpack(bytes: &[u8], dir: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else {
            return Err(format!(
                "The app's archive names {}",
                entry
                    .name()
                    .map_or_else(|e| e.to_string(), |n| n.into_owned())
            ));
        };
        let path = dir.join(name);
        if entry.is_dir() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut file =
            std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        std::io::copy(&mut entry, &mut file).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}
