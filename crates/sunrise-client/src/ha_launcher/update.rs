//! 启动器更新提示：官网上的 `version.json`，比内置的 build 新就在 Play 页显示横幅。
//! 失败一律静默（离线、被墙、网站没部署都不能影响启动）。
/// 更新通道：`false` 为正式版（读 `version.json`），`true` 为测试版（读 `beta.json`）。
/// 测试版由单独仓库 `starling-zh-cn-beta` 发版，正式版不受影响。
pub const BETA: bool = true;
const STABLE_URL: &str = "https://starling.wenrongxx.top/version.json";
const BETA_URL: &str = "https://starling.wenrongxx.top/beta.json";

/// 这个构建该读的更新源。
pub fn version_url() -> &'static str {
    if BETA { BETA_URL } else { STABLE_URL }
}

/// 本次构建的版本，发版时 +1（安卓 manifest 里还是上游的 0.9.0/14，靠这个区分）。
pub const BUILD: u32 = 61;
pub const VERSION: &str = "0.9.3-zh-cn.22-beta.4";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub version: String,
    pub page: String,
    pub notes: Option<String>,
    /// APK 的下载地址，按优先级排列：小更新包 → R2 → GitHub。
    pub urls: Vec<String>,
}

/// `version.json` 的内容：`{"build":16,"version":"0.9.0-zh-cn.16","page":"https://…","notes":"…"}`。
pub fn parse(text: &str) -> Option<Notice> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let build = u32::try_from(value.get("build")?.as_u64()?).ok()?;
    if build <= BUILD {
        return None;
    }
    Some(Notice {
        version: value
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned(),
        page: value
            .get("page")
            .and_then(|v| v.as_str())
            .unwrap_or("https://starling.wenrongxx.top/")
            .to_owned(),
        notes: value
            .get("notes")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        urls: {
            let mut urls: Vec<String> = value
                .get("apk_urls")
                .and_then(|v| v.as_array())
                .map(|list| {
                    list.iter()
                        .filter_map(|u| u.as_str())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            if let Some(update) = value.get("apk_update_url").and_then(|v| v.as_str())
                && !update.is_empty()
            {
                urls.insert(0, update.to_owned());
            }
            if urls.is_empty()
                && let Some(single) = value.get("apk_url").and_then(|v| v.as_str())
            {
                urls.push(single.to_owned());
            }
            urls
        },
    })
}

/// 拉一次 `version.json`；有更新返回 Some。任何失败都当作“没有更新”。
pub fn check() -> Option<Notice> {
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(4))
        .timeout(std::time::Duration::from_secs(8))
        .user_agent(concat!("Starling-zh/", env!("CARGO_PKG_VERSION")));
    builder = crate::ha_launcher::proxy::agent(builder, version_url());
    let text = builder.build().get(version_url()).call().ok()?.into_string().ok()?;
    parse(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_build_is_noticed_and_older_is_not() {
        let newer = r#"{"build":16,"version":"0.9.0-zh-cn.16","page":"https://example.com/x"}"#;
        let notice = parse(newer).unwrap();
        assert_eq!(notice.version, "0.9.0-zh-cn.16");
        assert_eq!(notice.page, "https://example.com/x");
        assert!(parse(r#"{"build":15,"version":"same"}"#).is_none());
        assert!(parse(r#"{"build":1}"#).is_none());
        assert!(parse("not json").is_none());
        let dual = r#"{"build":99,"version":"v","apk_urls":["https://r2/x.apk","https://gh/x.apk"]}"#;
        assert_eq!(parse(dual).unwrap().urls.len(), 2);
        assert!(parse(dual).unwrap().urls[0].contains("r2"));
    }

    #[test]
    fn a_missing_page_falls_back_to_the_site() {
        let notice = parse(r#"{"build":99,"version":"x"}"#).unwrap();
        assert_eq!(notice.page, "https://starling.wenrongxx.top/");
    }
}
