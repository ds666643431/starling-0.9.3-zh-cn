// LittleSkin / authlib-injector（Yggdrasil）登录。
//
// 协议：`POST <base>/authserver/authenticate`、`POST <base>/authserver/refresh`。
// 两步验证按社区通行约定处理：把验证码接在密码后面一起提交。
// 密码与验证码只用一次，不落盘、不进日志、不交给游戏。
//
// 角色（Profile）规则按 authlib-injector 启动器技术规范与 LittleSkin 的实际行为：
// - `authenticate` 只有在账号恰好一个角色时才回 `selectedProfile`；多角色、没有角色时
//   只有 `availableProfiles`（没有 `selectedProfile`）。
// - 这时由玩家从 `availableProfiles` 里选一个角色，再用 `selectedProfile` 调
//   `/authserver/refresh` 把令牌绑到该角色（启动器规范「账户的添加」第 3–5 步）。
// - 角色名可以是中文/日文/韩文与 LittleSkin 允许的符号，长度 3–16 字符。
use super::*;

pub(super) const DEFAULT_BASE: &str = "https://littleskin.cn/api/yggdrasil";
pub(super) const REFUSED: &str = "starling.account.error.ygg_refused";

/// 皮肤站上的一个角色（authlib-injector 档案）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// 32 位小写十六进制 UUID（无连字符）。
    pub uuid: String,
    /// 角色名（原样保留大小写与字符；LittleSkin 允许中文/符号）。
    pub name: String,
}

/// 一次登录的结果：可直接保存，或等玩家从多个角色里选一个。
pub enum Authenticated {
    Ready(Account, Secrets),
    Choose(Pending),
}

/// 已通过账号密码验证、但还要玩家选角色的登录（令牌尚未绑定角色，不落盘）。
pub struct Pending {
    base: String,
    client: String,
    access_token: String,
    profiles: Vec<Profile>,
}

impl Pending {
    /// 该账号下可选的角色（`availableProfiles`）。
    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    /// 选定角色：把令牌绑到该角色（`/authserver/refresh`）并返回可保存的账号。
    pub fn choose(self, uuid: &str) -> Result<(Account, Secrets), String> {
        let Some(profile) = self
            .profiles
            .iter()
            .find(|p| p.uuid.eq_ignore_ascii_case(uuid))
            .cloned()
        else {
            return Err("starling.account.error.ygg_profile".into());
        };
        let (account, secrets) = account_for(&self.base, &profile, &self.client, &self.access_token);
        bind(self.base, account, secrets)
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .redirects(0)
        .user_agent(&format!("starling/{}", env!("CARGO_PKG_VERSION")))
        .build()
}

fn exchange(endpoint: &str, body: Value) -> Result<Value, String> {
    let (status, value) = send(agent().post(endpoint), Some(Body::Json(body)), "LittleSkin")?;
    match status {
        200 => Ok(value),
        400 | 401 | 403 => Err(REFUSED.into()),
        429 => Err("starling.account.error.ygg_limit".into()),
        _ => Err("starling.account.error.ygg_unavailable".into()),
    }
}

/// 角色名是否可用：按 Unicode 字符计 1–16，允许中文/日文/韩文与 LittleSkin 允许的
/// `_ - , . [ ] { } + = ^` 等符号；只拒绝空、控制字符与空白。
fn profile_name_ok(name: &str) -> bool {
    let count = name.chars().count();
    (1..=16).contains(&count) && !name.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn clean_uuid(id: &str) -> String {
    id.replace('-', "").to_lowercase()
}

/// 从 JSON 的 `{id, name}` 读一个角色；UUID 与名字都要合法。
fn profile_from(value: &Value) -> Option<Profile> {
    let uuid = clean_uuid(&str_field(value, "id")?);
    let name = str_field(value, "name")?;
    if uuid.len() != 32 || !uuid.bytes().all(|b| b.is_ascii_hexdigit()) || !profile_name_ok(&name)
    {
        return None;
    }
    Some(Profile { uuid, name })
}

fn profiles_from(value: &Value) -> Vec<Profile> {
    value
        .get("availableProfiles")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(profile_from).collect())
        .unwrap_or_default()
}

fn account_for(base: &str, profile: &Profile, client: &str, access_token: &str) -> (Account, Secrets) {
    (
        Account {
            provider: Provider::LittleSkin,
            uuid: profile.uuid.clone(),
            name: profile.name.clone(),
            skin: None,
            cape: None,
            yggdrasil_base: Some(base.to_owned()),
        },
        Secrets {
            provider: Provider::LittleSkin,
            refresh_token: client.to_owned(),
            minecraft_token: access_token.to_owned(),
            minecraft_expires_at: now() + 3600,
            xuid: None,
        },
    )
}

/// 读 `authenticate` 的响应：令牌、可选角色列表、绑定的角色（若有）。
/// 返回 `(accessToken, availableProfiles, selectedProfile, 响应里是否有 selectedProfile)`。
fn parse_auth(
    value: &Value,
    client: &str,
) -> Result<(String, Vec<Profile>, Option<Profile>, bool), String> {
    let token = str_field(value, "accessToken")
        .filter(|t| !t.is_empty())
        .ok_or("starling.account.error.ygg_session")?;
    if value
        .get("clientToken")
        .and_then(Value::as_str)
        .is_some_and(|t| t != client)
    {
        return Err("starling.account.error.ygg_client".into());
    }
    let profiles = profiles_from(value);
    let selected_present = value
        .get("selectedProfile")
        .is_some_and(|p| !p.is_null());
    let selected = value.get("selectedProfile").and_then(profile_from);
    Ok((token, profiles, selected, selected_present))
}

/// 读 `refresh` 的响应：返回绑定到 `fallback` 角色（UUID 必须一致）的账号与新令牌。
fn decode_refresh(
    value: &Value,
    client: &str,
    base: &str,
    fallback: &Account,
) -> Result<(Account, Secrets), String> {
    let token = str_field(value, "accessToken")
        .filter(|t| !t.is_empty())
        .ok_or("starling.account.error.ygg_session")?;
    if value
        .get("clientToken")
        .and_then(Value::as_str)
        .is_some_and(|t| t != client)
    {
        return Err("starling.account.error.ygg_client".into());
    }
    let selected_present = value
        .get("selectedProfile")
        .is_some_and(|p| !p.is_null());
    let selected = value.get("selectedProfile").and_then(profile_from);
    if selected_present && selected.is_none() {
        return Err("starling.account.error.ygg_profile".into());
    }
    let Some(profile) = selected else {
        return Ok(account_for(base, &profile_of(fallback), client, &token));
    };
    if profile.uuid != fallback.uuid {
        return Err("starling.account.error.ygg_changed".into());
    }
    Ok(account_for(base, &profile, client, &token))
}

fn profile_of(account: &Account) -> Profile {
    Profile {
        uuid: account.uuid.clone(),
        name: account.name.clone(),
    }
}

/// 把刚登录拿到的令牌绑到选定的角色上（`/authserver/refresh` 带 `selectedProfile`）。
fn bind(base: String, account: Account, secrets: Secrets) -> Result<(Account, Secrets), String> {
    let body = json!({
        "accessToken": secrets.minecraft_token,
        "clientToken": secrets.refresh_token,
        "selectedProfile": {"id": account.uuid, "name": account.name},
        "requestUser": false,
    });
    let value = exchange(
        &format!("{}/authserver/refresh", base.trim_end_matches('/')),
        body,
    )
    .map_err(|e| {
        if e == REFUSED {
            "starling.account.error.ygg_profile".to_owned()
        } else {
            e
        }
    })?;
    let (mut renewed, secrets) = decode_refresh(&value, &secrets.refresh_token, &base, &account)?;
    update_textures(&base, &mut renewed);
    Ok((renewed, secrets))
}

/// LittleSkin 的材质：`GET {base}/sessionserver/session/minecraft/profile/{uuid}`，
/// 其中 textures 属性是 base64 的 JSON。
fn update_textures(base: &str, account: &mut Account) {
    let url = format!(
        "{}/sessionserver/session/minecraft/profile/{}",
        base.trim_end_matches('/'),
        account.uuid
    );
    let Ok((200, value)) = send(agent().get(&url), None, "LittleSkin profile") else {
        return;
    };
    let Some(encoded) = value
        .get("properties")
        .and_then(Value::as_array)
        .and_then(|list| list.iter().find(|p| p.get("name").and_then(Value::as_str) == Some("textures")))
        .and_then(|p| p.get("value").and_then(Value::as_str))
    else {
        return;
    };
    let Some(raw) = base64_decode(encoded) else {
        return;
    };
    let Ok(textures) = serde_json::from_slice::<Value>(&raw) else {
        return;
    };
    let tex = &textures["textures"];
    account.skin = str_field(&tex["SKIN"], "url").map(|url| {
        let model = if tex["SKIN"]["metadata"]["model"] == "slim" {
            "slim"
        } else {
            "classic"
        };
        (url, model.into())
    });
    account.cape = str_field(&tex["CAPE"], "url");
}

/// 小工具：解 base64（标准字母表，忽略换行）。
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => (byte - b'A') as u32,
            b'a'..=b'z' => (byte - b'a') as u32 + 26,
            b'0'..=b'9' => (byte - b'0') as u32 + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// 登录。`base` 是皮肤站的 Yggdrasil 根地址（例如 LittleSkin 的
/// `https://littleskin.cn/api/yggdrasil`）；`otp` 为空表示没有两步验证。
///
/// 账号只有一个角色（或响应已绑定角色）时直接登录成功；多个角色时返回
/// [`Authenticated::Choose`]，由玩家选一个后 [`Pending::choose`] 完成绑定。
pub fn authenticate(
    base: &str,
    username: &str,
    password: &str,
    otp: &str,
) -> Result<Authenticated, String> {
    if username.trim().is_empty() || password.is_empty() {
        return Err("starling.account.error.ygg_credentials".into());
    }
    if !otp.is_empty() && (otp.len() != 6 || !otp.bytes().all(|b| b.is_ascii_digit())) {
        return Err("starling.account.error.ygg_otp_invalid".into());
    }
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| "starling.account.error.ygg_random")?;
    let client: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let password = if otp.is_empty() {
        password.to_owned()
    } else {
        format!("{password}{otp}")
    };
    let base = base.trim_end_matches('/').to_owned();
    let value = exchange(
        &format!("{base}/authserver/authenticate"),
        json!({
            "agent": {"name": "Minecraft", "version": 1},
            "username": username.trim(),
            "password": password,
            "clientToken": client,
            "requestUser": false,
        }),
    )?;
    let (token, profiles, selected, selected_present) = parse_auth(&value, &client)?;
    let base = base.as_str();
    // 1) 响应已经绑定了一个有效角色：直接用。
    if let Some(profile) = selected {
        let (mut account, secrets) = account_for(base, &profile, &client, &token);
        update_textures(base, &mut account);
        return Ok(Authenticated::Ready(account, secrets));
    }
    // 2) 没有绑定角色：没角色 → 明确说“先创建角色”；有角色 → 选角/绑定。
    if profiles.is_empty() {
        return Err(if selected_present {
            "starling.account.error.ygg_profile".into()
        } else {
            "starling.account.error.ygg_no_role".into()
        });
    }
    if profiles.len() == 1 {
        let (account, secrets) = account_for(base, &profiles[0], &client, &token);
        let (renewed, secrets) = bind(base.to_owned(), account, secrets)?;
        return Ok(Authenticated::Ready(renewed, secrets));
    }
    Ok(Authenticated::Choose(Pending {
        base: base.to_owned(),
        client,
        access_token: token,
        profiles,
    }))
}

/// 用保存的 token 续期。
pub(super) fn refresh(account: &Account, secrets: &Secrets) -> Result<(Account, Secrets), String> {
    let base = account.yggdrasil_base.as_deref().unwrap_or(DEFAULT_BASE);
    let value = exchange(
        &format!("{}/authserver/refresh", base.trim_end_matches('/')),
        json!({
            "accessToken": secrets.minecraft_token,
            "clientToken": secrets.refresh_token,
            "selectedProfile": {"id": account.uuid, "name": account.name},
            "requestUser": false,
        }),
    )?;
    let (mut renewed, secrets) =
        decode_refresh(&value, &secrets.refresh_token, base.trim_end_matches('/'), account)?;
    update_textures(base, &mut renewed);
    Ok((renewed, secrets))
}

pub(super) fn fresh(account: &Account, secrets: Secrets) -> Result<(Account, Secrets), String> {
    if secrets.minecraft_expires_at > now() + 1200 {
        return Ok((account.clone(), secrets));
    }
    refresh(account, &secrets)
}

/// 现拉皮肤站的材质：返回 (皮肤 URL, "classic"|"slim")。
pub fn textures(base: &str, uuid: &str) -> Option<(String, String)> {
    let url = format!(
        "{}/sessionserver/session/minecraft/profile/{}",
        base.trim_end_matches('/'),
        uuid
    );
    let (status, value) = send(agent().get(&url), None, "LittleSkin profile").ok()?;
    if status != 200 {
        return None;
    }
    let encoded = value
        .get("properties")?
        .as_array()?
        .iter()
        .find(|p| p.get("name").and_then(Value::as_str) == Some("textures"))?
        .get("value")?
        .as_str()?;
    let raw = base64_decode(encoded)?;
    let payload: Value = serde_json::from_slice(&raw).ok()?;
    let skin = payload.get("textures")?.get("SKIN")?;
    let url = skin.get("url")?.as_str()?.to_owned();
    let model = if skin
        .get("metadata")
        .and_then(|m| m.get("model"))
        .and_then(Value::as_str)
        == Some("slim")
    {
        "slim"
    } else {
        "classic"
    };
    Some((url, model.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(uuid: &str, name: &str) -> Account {
        Account {
            provider: Provider::LittleSkin,
            uuid: uuid.to_owned(),
            name: name.to_owned(),
            skin: None,
            cape: None,
            yggdrasil_base: Some("https://littleskin.cn/api/yggdrasil".into()),
        }
    }

    #[test]
    fn profile_names_follow_littleskin_rules() {
        for ok in ["Steve", "Player_1", "小明同学", "あいう", "角色-A.1", "a=b+c"] {
            assert!(profile_name_ok(ok), "{ok} should be accepted");
        }
        for bad in ["", "has space", "tab\tname", "0123456789abcdef0"] {
            assert!(!profile_name_ok(bad), "{bad} should be refused");
        }
        // 16 个中文字符是按字符计数（不是字节）。
        assert!(profile_name_ok(&"中".repeat(16)));
        assert!(!profile_name_ok(&"中".repeat(17)));
    }

    #[test]
    fn auth_response_parses_roles_with_unicode_names() {
        let value = json!({
            "accessToken": "token-1",
            "clientToken": "client-1",
            "availableProfiles": [
                {"id": "C2D09069FE733C81AAAA8C161CE55852", "name": "小明"},
                {"id": "01234567-89ab-cdef-0123-456789abcdef", "name": "Steve"}
            ]
        });
        let (token, profiles, selected, selected_present) =
            parse_auth(&value, "client-1").unwrap();
        assert_eq!(token, "token-1");
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].uuid, "c2d09069fe733c81aaaa8c161ce55852");
        assert_eq!(profiles[0].name, "小明");
        assert_eq!(profiles[1].uuid, "0123456789abcdef0123456789abcdef");
        assert!(selected.is_none());
        assert!(!selected_present);
    }

    #[test]
    fn auth_response_keeps_a_bound_profile() {
        let value = json!({
            "accessToken": "t",
            "clientToken": "c",
            "availableProfiles": [{"id": "0123456789abcdef0123456789abcdef", "name": "Player"}],
            "selectedProfile": {"id": "0123456789abcdef0123456789abcdef", "name": "Player"}
        });
        let (_, profiles, selected, selected_present) = parse_auth(&value, "c").unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(selected.unwrap().name, "Player");
        assert!(selected_present);
    }

    #[test]
    fn auth_response_without_roles_has_nothing_to_pick() {
        let value = json!({
            "accessToken": "t",
            "clientToken": "c",
            "availableProfiles": []
        });
        let (_, profiles, selected, selected_present) = parse_auth(&value, "c").unwrap();
        assert!(profiles.is_empty());
        assert!(selected.is_none());
        assert!(!selected_present);
        // 账号没有角色（也没有 selectedProfile）时 `authenticate` 报 ygg_no_role。
    }

    #[test]
    fn auth_response_checks_client_token() {
        let value = json!({"accessToken": "t", "clientToken": "other"});
        assert_eq!(
            parse_auth(&value, "mine").unwrap_err(),
            "starling.account.error.ygg_client"
        );
    }

    #[test]
    fn refresh_binds_and_keeps_the_unicode_name() {
        let fallback = account("c2d09069fe733c81aaaa8c161ce55852", "小明");
        let value = json!({
            "accessToken": "new-token",
            "clientToken": "client-1",
            "availableProfiles": [{"id": "c2d09069fe733c81aaaa8c161ce55852", "name": "小明"}],
            "selectedProfile": {"id": "c2d09069fe733c81aaaa8c161ce55852", "name": "小明"}
        });
        let (renewed, secrets) = decode_refresh(&value, "client-1", "https://s/api/yggdrasil", &fallback).unwrap();
        assert_eq!(renewed.uuid, fallback.uuid);
        assert_eq!(renewed.name, "小明");
        assert_eq!(secrets.minecraft_token, "new-token");
        assert_eq!(secrets.refresh_token, "client-1");
    }

    #[test]
    fn refresh_accepts_a_response_without_selected_profile() {
        let fallback = account("0123456789abcdef0123456789abcdef", "Player");
        let value = json!({"accessToken": "new-token", "clientToken": "client-1"});
        let (renewed, _) = decode_refresh(&value, "client-1", "https://s/api/yggdrasil", &fallback).unwrap();
        assert_eq!(renewed.uuid, fallback.uuid);
        assert_eq!(renewed.name, "Player");
    }

    #[test]
    fn refresh_refuses_a_different_profile() {
        let fallback = account("0123456789abcdef0123456789abcdef", "Player");
        let value = json!({
            "accessToken": "t",
            "selectedProfile": {"id": "ffffffffffffffffffffffffffffffff", "name": "Other"}
        });
        assert_eq!(
            decode_refresh(&value, "c", "https://s/api/yggdrasil", &fallback).unwrap_err(),
            "starling.account.error.ygg_changed"
        );
    }

    /// 读一个 HTTP 请求（头 + Content-Length 指定的体）。
    fn read_request(stream: &mut std::net::TcpStream) -> String {
        use std::io::Read;
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    data.extend_from_slice(&buf[..n]);
                    if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&data[..pos + 4]).to_lowercase();
                        let len = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if data.len() >= pos + 4 + len {
                            break;
                        }
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&data).into_owned()
    }

    /// 本地假皮肤站：按 `mode` 回 authenticate / refresh，并记录收到的请求。
    fn ygg_server(mode: &'static str) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::Write;
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = requests.clone();
        std::thread::spawn(move || {
            for _ in 0..6 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let request = read_request(&mut stream);
                log.lock().unwrap().push(request.clone());
                let request_line = request.lines().next().unwrap_or("").to_owned();
                let body = request.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
                let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
                let client = parsed["clientToken"].as_str().unwrap_or("").to_owned();
                let (status, response) = if request_line.contains("/authserver/authenticate") {
                    let profiles = if mode == "multi" {
                        json!([
                            {"id": "c2d09069fe733c81aaaa8c161ce55852", "name": "小明"},
                            {"id": "0123456789abcdef0123456789abcdef", "name": "Steve"}
                        ])
                    } else {
                        json!([{"id": "0123456789abcdef0123456789abcdef", "name": "小明"}])
                    };
                    if mode == "none" {
                        (
                            200,
                            json!({"accessToken": "token-1", "clientToken": client, "availableProfiles": []}),
                        )
                    } else if mode == "bound" {
                        (
                            200,
                            json!({
                                "accessToken": "token-1",
                                "clientToken": client,
                                "availableProfiles": profiles,
                                "selectedProfile": {"id": "0123456789abcdef0123456789abcdef", "name": "小明"}
                            }),
                        )
                    } else {
                        (
                            200,
                            json!({"accessToken": "token-1", "clientToken": client, "availableProfiles": profiles}),
                        )
                    }
                } else if request_line.contains("/authserver/refresh") {
                    let selected = parsed["selectedProfile"].clone();
                    (
                        200,
                        json!({
                            "accessToken": "token-2",
                            "clientToken": client,
                            "availableProfiles": [selected.clone()],
                            "selectedProfile": selected
                        }),
                    )
                } else {
                    (404, json!({"error": "not found"}))
                };
                let text = response.to_string();
                let reply = format!(
                    "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    if status == 200 { "OK" } else { "Error" },
                    text.len()
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}/api/yggdrasil"), requests)
    }

    fn post_body(request: &str) -> Value {
        serde_json::from_str(request.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("")).unwrap()
    }

    #[test]
    fn multi_role_login_asks_for_a_role_and_binds_the_choice() {
        let (base, requests) = ygg_server("multi");
        let outcome = authenticate(&base, "user@example.com", "pw", "").unwrap();
        let Authenticated::Choose(pending) = outcome else {
            panic!("expected a role choice");
        };
        let names: Vec<_> = pending.profiles().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["小明", "Steve"]);
        let (account, secrets) = pending
            .choose("c2d09069fe733c81aaaa8c161ce55852")
            .unwrap();
        assert_eq!(account.provider, Provider::LittleSkin);
        assert_eq!(account.uuid, "c2d09069fe733c81aaaa8c161ce55852");
        assert_eq!(account.name, "小明");
        assert_eq!(account.yggdrasil_base.as_deref(), Some(base.as_str()));
        assert_eq!(secrets.minecraft_token, "token-2");
        let reqs = requests.lock().unwrap();
        let auth = post_body(&reqs[0]);
        assert_eq!(auth["username"], "user@example.com");
        assert_eq!(auth["password"], "pw");
        assert!(reqs[1].starts_with("POST /api/yggdrasil/authserver/refresh "));
        let bind = post_body(&reqs[1]);
        assert_eq!(bind["accessToken"], "token-1");
        assert_eq!(bind["selectedProfile"]["id"], "c2d09069fe733c81aaaa8c161ce55852");
        assert_eq!(bind["selectedProfile"]["name"], "小明");
    }

    #[test]
    fn single_role_login_binds_the_only_role() {
        let (base, requests) = ygg_server("single");
        let Authenticated::Ready(account, secrets) = authenticate(&base, "user@example.com", "pw", "").unwrap()
        else {
            panic!("expected signed in");
        };
        assert_eq!(account.name, "小明");
        assert_eq!(secrets.minecraft_token, "token-2");
        let reqs = requests.lock().unwrap();
        let refresh = reqs
            .iter()
            .find(|r| r.starts_with("POST /api/yggdrasil/authserver/refresh "))
            .expect("the single role must be bound with refresh");
        assert_eq!(post_body(refresh)["selectedProfile"]["name"], "小明");
    }

    #[test]
    fn a_bound_profile_logs_in_without_refreshing() {
        let (base, requests) = ygg_server("bound");
        let Authenticated::Ready(account, secrets) = authenticate(&base, "user@example.com", "pw", "").unwrap()
        else {
            panic!("expected signed in");
        };
        assert_eq!(account.name, "小明");
        assert_eq!(secrets.minecraft_token, "token-1");
        assert!(
            !requests
                .lock()
                .unwrap()
                .iter()
                .any(|r| r.contains("/authserver/refresh"))
        );
    }

    #[test]
    fn account_without_roles_reports_no_role() {
        let (base, _) = ygg_server("none");
        assert_eq!(
            authenticate(&base, "user@example.com", "pw", "").err(),
            Some("starling.account.error.ygg_no_role".to_owned())
        );
    }

    #[test]
    fn two_factor_code_is_appended_to_the_password() {
        let (base, requests) = ygg_server("single");
        let _ = authenticate(&base, "user@example.com", "pw", "123456").unwrap();
        {
            let reqs = requests.lock().unwrap();
            assert_eq!(post_body(&reqs[0])["password"], "pw123456");
        }
        assert_eq!(
            authenticate(&base, "user@example.com", "pw", "12345").err(),
            Some("starling.account.error.ygg_otp_invalid".to_owned())
        );
        assert_eq!(
            authenticate(&base, "user@example.com", "pw", "12345a").err(),
            Some("starling.account.error.ygg_otp_invalid".to_owned())
        );
    }

    #[test]
    fn pending_choose_only_accepts_its_own_profiles() {
        // 不触发网络：未知 UUID 在绑定前就被拒绝。
        let pending = Pending {
            base: "https://littleskin.cn/api/yggdrasil".into(),
            client: "c".into(),
            access_token: "t".into(),
            profiles: vec![Profile {
                uuid: "0123456789abcdef0123456789abcdef".into(),
                name: "小明".into(),
            }],
        };
        assert_eq!(
            pending.choose("ffffffffffffffffffffffffffffffff").unwrap_err(),
            "starling.account.error.ygg_profile"
        );
    }
}
