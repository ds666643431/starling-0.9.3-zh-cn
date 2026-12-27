//! raw.githubusercontent.com 上的文件（Mojang 的 bedrock-samples）。
//!
//! 这个域名在部分网络（例如国内）不可达：`Connect error: No route to host`。
//! 因此直连失败时依次尝试几个**公开的 GitHub 加速镜像**；都失败才报错。
use std::time::Duration;

const DIRECT: &str = "https://raw.githubusercontent.com";
/// 公开镜像：都接受 `/<镜像前缀>/https://raw.githubusercontent.com/...` 的形式。
const MIRRORS: [&str; 7] = [
    "https://ghproxy.net",
    "https://gh-proxy.com",
    "https://ghfast.top",
    "https://gh-proxy.net",
    "https://github.moeyy.xyz",
    "https://ghproxy.cc",
    "https://gh.llkk.cc",
];
/// 上次成功的线路（0 = 直连，i+1 = MIRRORS[i]）：后续文件先走它，
/// 免得每个文件都先等一遍不可达的直连超时。
static PREFERRED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);

/// 下载 `owner/repo/revision/source` 的内容。
pub fn get(
    agent: &ureq::Agent,
    owner: &str,
    repo: &str,
    revision: &str,
    source: &str,
) -> Result<Vec<u8>, String> {
    let raw = format!("{DIRECT}/{owner}/{repo}/{revision}/{source}");
    let urls: Vec<String> = [raw.clone()]
        .into_iter()
        .chain(MIRRORS.iter().map(|mirror| format!("{mirror}/{raw}")))
        .collect();
    let preferred = PREFERRED.load(std::sync::atomic::Ordering::Relaxed);
    let start = if preferred < urls.len() { preferred } else { 0 };
    let began = std::time::Instant::now();
    let mut last = String::new();
    for step in 0..urls.len() {
        // 一次拉取最多等 22 秒：镜像慢/挂住时不再挨个等到超时，交给调用方跳过。
        if step > 0 && began.elapsed() > std::time::Duration::from_secs(22) {
            break;
        }
        let i = (start + step) % urls.len();
        match fetch(agent, &urls[i]) {
            Ok(bytes) => {
                if preferred != i {
                    log::info!("Starling: touch textures from {}", urls[i]);
                }
                PREFERRED.store(i, std::sync::atomic::Ordering::Relaxed);
                return Ok(bytes);
            }
            Err(error) => last = format!("{}: {error}", urls[i]),
        }
    }
    Err(last)
}

fn fetch(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut agent
            .get(url)
            .call()
            .map_err(|e| e.to_string())?
            .into_reader(),
        &mut bytes,
    )
    .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// 给两个抓取器共用的短超时 agent：不可达的地址要尽快失败，换镜像。
pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(3))
        .timeout_read(Duration::from_secs(6))
        .build()
}
