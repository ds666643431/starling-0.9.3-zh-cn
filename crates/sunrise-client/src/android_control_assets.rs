// Adapted from Horizon Android (MIT). Copyright (c) 2026 Ludovic Marie and the Horizon contributors.
// See THIRD_PARTY_NOTICES.md and LICENSE.
use crate::Result;
use std::{fs, path::Path};
pub fn fetch(root: &Path, progress: impl Fn(u64, u64)) -> Result<()> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../packaging/android/bedrock-controls.json"
    ))?;
    let revision = manifest["revision"]
        .as_str()
        .ok_or("Missing control revision")?;
    let target = root.join("assets/minecraft/textures/gui/bedrock");
    // 短超时：不可达时尽快失败，交给调用方跳过（原版触控贴图没有也能玩，用 Starling 自己的按钮）。
    let agent = crate::github_raw::agent();
    let entries = manifest["files"]
        .as_array()
        .ok_or("Missing control files")?;
    struct Job {
        name: String,
        source: String,
        hash: String,
        size: u64,
        file: std::path::PathBuf,
    }
    // 已经下好且校验过的跳过；剩下的并行下载。
    let mut jobs: Vec<Job> = Vec::new();
    for entry in entries {
        let name = entry["path"].as_str().ok_or("Missing control path")?;
        let hash = entry["sha256"].as_str().ok_or("Missing control checksum")?;
        let size = entry["size"]
            .as_u64()
            .filter(|n| *n <= 1024 * 1024)
            .ok_or("Invalid control size")?;
        let relative = Path::new(name);
        if relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Invalid control destination".into());
        }
        let file = target.join(relative);
        if fs::read(&file).is_ok_and(|data| {
            data.len() as u64 == size && format!("{:x}", Sha256::digest(data)) == hash
        }) {
            continue;
        }
        let source = if name == "LICENSE.md" {
            "LICENSE.md".into()
        } else {
            format!(
                "resource_pack/textures/{}",
                entry["source"].as_str().ok_or("Missing control source")?
            )
        };
        jobs.push(Job {
            name: name.to_owned(),
            source,
            hash: hash.to_owned(),
            size,
            file,
        });
    }
    let total = jobs.len() as u64;
    progress(0, total);
    if jobs.is_empty() {
        return Ok(());
    }
    // 4 个线程并行：一个失败就停掉其余（已下好的文件下次跳过）。
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicU64::new(0);
    let abort = std::sync::atomic::AtomicBool::new(false);
    let failed: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    std::thread::scope(|scope| {
        let workers = 3usize.min(jobs.len());
        for _ in 0..workers {
            scope.spawn(|| {
                let agent = crate::github_raw::agent();
                loop {
                    if abort.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let result = (|| -> std::result::Result<(), String> {
                        let bytes = crate::github_raw::get(
                            &agent,
                            "Mojang",
                            "bedrock-samples",
                            revision,
                            &job.source,
                        )
                        .map_err(|e| format!("{}: {e}", job.name))?;
                        if bytes.len() as u64 != job.size
                            || format!("{:x}", Sha256::digest(&bytes)) != job.hash
                        {
                            return Err(format!("{}: checksum mismatch", job.name));
                        }
                        fs::create_dir_all(
                            job.file.parent().ok_or("Missing texture parent")?,
                        )
                        .map_err(|e| e.to_string())?;
                        fs::write(&job.file, bytes).map_err(|e| e.to_string())?;
                        Ok(())
                    })();
                    if let Err(e) = result {
                        log::warn!("control texture {e}");
                        if let Ok(mut slot) = failed.lock()
                            && slot.is_none()
                        {
                            *slot = Some(e);
                        }
                        abort.store(true, std::sync::atomic::Ordering::Relaxed);
                        break;
                    }
                    done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
        let began = std::time::Instant::now();
        loop {
            let d = done.load(std::sync::atomic::Ordering::Relaxed);
            progress(d, total);
            if d >= total || abort.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            // 镜像被限速/挂住：40 秒还没下完就放弃（已下好的文件下次继续，不阻塞安装）。
            if began.elapsed() > std::time::Duration::from_secs(40) {
                abort.store(true, std::sync::atomic::Ordering::Relaxed);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    if let Some(e) = failed.into_inner().unwrap_or_else(|p| p.into_inner()) {
        return Err(format!("Control textures: {e}").into());
    }
    if done.load(std::sync::atomic::Ordering::Relaxed) < total {
        return Err("Control textures: timed out".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "downloads the pinned control textures from Mojang"]
    fn fresh_resources_receive_the_complete_verified_overlay() {
        let root =
            std::env::temp_dir().join(format!("starling-fresh-controls-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fetch(&root, |_, _| {}).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../packaging/android/bedrock-controls.json"
        ))
        .unwrap();
        for entry in manifest["files"].as_array().unwrap() {
            let path = root
                .join("assets/minecraft/textures/gui/bedrock")
                .join(entry["path"].as_str().unwrap());
            assert_eq!(
                fs::metadata(path).unwrap().len(),
                entry["size"].as_u64().unwrap()
            );
        }
        // A restart uses the already verified local files.
        fetch(&root, |_, _| {}).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
