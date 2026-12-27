# Starling 0.9.3 汉化版（Android）源码

> **非官方汉化分支。** Starling 是 [Sunrise](https://github.com/sunrise-org/sunrise)（Minecraft: Java Edition 26.3 的 Rust 重写）的 Android 移植；本仓库是社区维护的简体中文本地化分支（`wenrongxx 汉化版`），不是 Mojang、Microsoft、Sunrise 或 Starling 官方发布。
>
> 本项目与 Minecraft 无关，也未获 Mojang/Microsoft 认可。源码和构建产物**不包含**任何 Minecraft 游戏文件、资源或数据；游玩需要你自己合法拥有的 Minecraft: Java Edition 26.3。

| 项目 | 内容 |
| --- | --- |
| 上游基础 | Starling 0.9.3（Android，基于 Sunrise；游戏构建 `e8f7d1528fd3384287110e52b62f770e0bae0df6`） |
| 本源码快照 | `0.9.3-zh-cn.22-beta.4`（版本码 22，构建号 61），2026-12-27 |
| 目标平台 | Android 8+，`arm64-v8a`（原生模组 / Compile v2 仅 arm64） |
| 包名（测试版） | `io.github.juanluci.horizonn.beta`，数据目录 `StarlingBeta` |
| 源码语言 | Rust（edition 2024）+ Python 构建脚本 + Java（Android 外壳） |
| 许可 | PolyForm Shield 1.0.0 + Sunrise Additional Terms 1.0（详见 [LICENSE](LICENSE)、[LICENSING.md](LICENSING.md)、[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)、[LICENSES/](LICENSES/)） |

上游原始 README 保留为 [README.upstream.md](README.upstream.md)，可用来了解 Starling/Sunrise 的完整功能、架构与上游构建说明。本文件只讲**这个汉化分支**。

---

## 1. 这个源码包是什么

- 一份可自行构建的 **Starling 0.9.3 汉化版完整源码快照**（18,000+ 文件，约 250 MB，解压后）。
- 本包已做隐私与凭据清理（逐项审计、已替换内容和保留项见 §6）；同批另提供**匿名版** `starling-0.9.3-zh-cn-src-neutral.zip`（去掉汉化作者署名/仓库/站点，详见 §6.3）。
- 包含：`crates/`（游戏与启动器 Rust 源码）、`packaging/android/`（Android 外壳、资源和构建脚本）、`tools/`（构建/校验/测试工具）、`docs/`、`mods/`、`native-mods/`、`benchmarks/`、`extras/`、`third_party/` 等。
- **不包含**（已从分享包中剔除，构建时按需生成或自备）：
  - `.git/`（没有提交历史；构建分库前请先 `git init` 并提交一次，见 §3）；
  - `target/`、`.local/`（构建产物与 Minecraft 准备资源；后者来自正版游戏，**不可分发**）；
  - 签名密钥/密码、账号凭据、日志、APK/AAB、`.env`、`local.properties` 等本机或敏感文件；
  - 本分支开发机上的构建脚本、本地代理/证书、测试记录等开发辅助文件（不在源码树内，未打包）。
- 源码包内的 `CLAUDE.md` 已由符号链接整理为普通文件（内容同 `AGENTS.md`），便于在 Windows 上解压使用。

> 这不是可玩的 APK。需要自行构建；构建好的 APK 同样不含游戏文件，玩家首次启动时从 Mojang 服务器下载并在手机上准备（或用自己电脑准备后导入，见上游 README）。

---

## 2. 汉化分支做了什么

改动集中在 `crates/starling-*`、`crates/sunrise-client*`、`crates/starling-platform/assets/lang/`、`packaging/android/`；共约 110 个上游文件 + 后续 beta 修复。

### 2.1 简体中文本地化
- **运行时英→中映射表**：`crates/sunrise-client/src/i18n_zh.rs`（`Ui::text` / `Ui::text_line` 绘制时按原文查表；未命中会写 `i18n_missing:` 日志方便补译）。
- **语言资源**：`crates/starling-platform/assets/lang/zh_cn.json`、`en_us.json`（含 `starling.account.*`、`starling.mods.native.*`、`starling.native_builds.*` 等键）。
- 覆盖范围：启动器（登录/账号/版本选择/目录/设置）、标题与账户界面、设置与 Sunrise 设置（含设置搜索修复）、首次启动引导与准备步骤、模组页与「目录」（Catalog）、模组浏览器、皮肤/披风、LittleSkin 登录、原生模组编译与报错、常见失败提示等。
- CJK 字形回退/缺字修复；`Catalog`、LittleSkin 提示、账户显示/隐藏密码按钮布局等针对中文调整。
- 仍为英文的部分：模组作者写的简介、Rust 编译器原始报错、第三方名称、少量未及覆盖的边角文案（欢迎继续在 `i18n_zh.rs` / `lang/*.json` 里补）。

### 2.2 LittleSkin 登录（Yggdrasil / authlib-injector）
- 新增 `starling-account` 的 LittleSkin 提供方：`crates/starling-account/src/littleskin.rs`、`profiles.rs`、`lib.rs`。
- 登录表单：服务器（默认 `https://littleskin.cn/api/yggdrasil`，可改）、邮箱或角色名、密码；**无二步验证码输入**（LittleSkin 本身没有 2FA）。
- 角色处理：
  - 单角色：直接登录并绑定；
  - 多角色：进入「选择要登录的角色」页面选择（最多 12 个角色 + 返回），再绑定；
  - 无角色：提示先去 LittleSkin「角色管理」创建角色；
  - 角色名允许中文/日文/韩文及 LittleSkin 允许的符号（1–16 字符）；`refresh` 携带 `selectedProfile` 绑定，避免多角色账号每次重选。
- 完整接入点：`crates/sunrise-client/src/accounts.rs`、`ha_launcher/{login,account,launcher_pages}.rs`、`title/account.rs`、`sunrise-client-gameplay/src/game/starling/setup/{account_form,mod,onboarding}.rs`、`game/runtime/control/starling.rs`；`littleskin.rs` 内含本地 mock Yggdrasil 服务器的单元测试（覆盖多角色选择/绑定、单角色、已绑定不刷新、无角色、OTP 参数、CJK 角色名等）。
- 原有 Microsoft 登录与 Ely.by 登录保留；LittleSkin 的令牌按平台方式保存在 Android Keystore 加密存储中，不写入日志。
- LittleSkin 是第三方皮肤站，其账号/隐私条款由 LittleSkin 自己规定；本项目与其无隶属关系。

### 2.3 原生模组 / Compile v2（beta.4 修复）
- 修复 Mods 页勾选原生模组后「编译」按钮不出现、要滚动/拖动才出现的问题：`poll_native_builds` 在 `native_game` 变化时触发 Options 布局重建（`options.layout_changed()`）。
- 编译确认卡片、钓鱼等待条、进度、错误、旧构建提示全部中文化；新增 `starling.native_builds.*` 语言键。
- 区分 **GitHub 访问失败** 与 **构建服务器失败**（不再把 GitHub 失败误报成“无法连接构建服务器”）；下载中断单独提示。
- store 判定模组不兼容或部分模组编译失败时，先给中文说明（“很可能是模组与当前 Starling 版本的模组 API 不兼容…”），再附原始编译错误。
- Compile v2 下隐藏不起作用的「使用 GitHub（较慢）」按钮（走 store 时该选项不会改走 GitHub 机器编译）。
- 编译逻辑仍在 `crates/sunrise-client-gameplay/src/game/starling/native_builds.rs`：先从 `starling-client/mod-builds` 取本构建的模组库，缺失的交给官方构建服务（`packaging/android/build-server.txt`）编译；返回结果发布到 GitHub release 后由 App 下载。

### 2.4 测试版通道与构建脚本
- `packaging/android/build_apk.py`：新增/使用 `--beta` 变体包（`io.github.juanluci.horizonn.beta`、`StarlingBeta` 数据目录、版本后缀 `-beta.N`）；`VERSION_NAME = "0.9.3-zh-cn.22"`、`VERSION_CODE = 22`；并适配 cargo-ndk 4.x 的库输出路径（`fast/` 与 `fast/deps/`/`emutls`）。
- `crates/sunrise-client/src/ha_launcher/update.rs`：测试版更新通道（`BETA = true`、`BUILD = 61`、`VERSION = "0.9.3-zh-cn.22-beta.4"`，读取 `beta.json`）；正式/测试通道地址见该文件顶部。
- 品牌与入口：`launcher_pages.rs` 的版本行 `… · wenrongxx 汉化版`；`platform.rs` 的汉化仓库链接；`update.rs` 的站点地址。要改成自己的渠道/匿名发布，见 §6.3。

---

## 3. 从源码构建

> 推荐 **Linux / macOS**（或 WSL2）。上游 CI 用 Ubuntu；本快照在 macOS 上构建验证过。Windows 原生环境未验证（`rsync`、符号链接、大小写等易出问题）。

### 3.1 环境要求
- **Rust 1.99.1**（`tools/ci/rust-version`；商店底库和原生模组加载器都按它构建，换版本会导致 store 库不被加载）：
  ```sh
  bash tools/ci/rustup_install.sh --profile minimal --component rust-src --target aarch64-linux-android
  # 或手动：rustup toolchain install 1.99.1 --profile minimal --component rust-src --target aarch64-linux-android
  ```
- **cargo-ndk**：官方 CI 用 `3.5.4`；本分支 `build_apk.py` 也兼容 4.x（会从 `fast/` 找 dylib）。推荐：
  ```sh
  cargo install cargo-ndk --version 3.5.4 --locked
  ```
- **Android SDK / NDK**：`build-tools;35.0.0`、`platforms;android-36`、`ndk;28.2.13676358`（`build_apk.py` 固定这些版本；`ANDROID_HOME` / `ANDROID_NDK_HOME` 指向它们）。
- **JDK 25**（`JAVA_HOME`）；**Python 3.11+**（`tools/android_native_sdk.py` 使用标准库 `tomllib`；CI 用 3.12；3.10 及以下缺 `tomllib` 会失败）；**git**、**rsync**、常见 C/C++ 工具链。
- 磁盘：源码 250 MB + 依赖与构建缓存（`target/` 很大），建议预留 ≥ 15 GB；内存建议 ≥ 16 GB（fast profile 很吃内存，官方 CI 用 3 个并行任务 + swap）。

### 3.2 准备：初始化 git 并做「分库」staging
源码包不带 `.git`，而 `prebuilt_game.py stage` 依赖 git 仓库与提交通道；同时 **Compile v2 需要分库版本**（`libsunrise_mod_host.so` 等 dylib + `functions.json` / `internals.json` / `loops.json` 槽位）。请在源码根目录操作：

```sh
git init
git add -A
git commit -m "starling 0.9.3 zh-cn source snapshot"

# 1) 生成 staged 源码（带替换槽位），输出 staged 目录路径
staged=$(python3 tools/prebuilt_game.py stage "$PWD/../staging" --widen | tail -1)
# 2) 用 staged 树覆盖当前源码（官方 CI 的写法；--delete 以 staged 为准，请先提交）
rsync -a --delete --exclude .git --exclude target "$staged/" ./
ls functions.json internals.json loops.json
# 3) 生成 dylib 化的游戏 + 原生 mod API（mod-host / mod-vocab 等）
python3 tools/android_native_sdk.py prepare
```

- 如果只是做单库/普通 APK（不编原生模组），可以跳过 staging，直接跑 §3.3（但 Compile v2 不可用；见 §5）。
- `rsync --delete` 会以 staged 树为准；请确保新增文件（如本 README）已提交，或在干净副本里操作。

### 3.3 构建 beta APK（arm64 分库）

```sh
export JAVA_HOME=/path/to/jdk-25            # 你的 JDK 25
export ANDROID_HOME=/path/to/Android/Sdk
export ANDROID_NDK_HOME=/path/to/android-ndk-r28c
export RUSTUP_TOOLCHAIN=1.99.1

# 与上游 0.9.3 保持同一游戏身份：store 里 e8f7 的库/底库才与本 APK 匹配
export SUNRISE_GAME_BUILD_ID=e8f7d1528fd3384287110e52b62f770e0bae0df6
export SUNRISE_ANDROID_BUILD_COMMIT=e8f7d1528fd3384287110e52b62f770e0bae0df6
# 分库开关（build_apk.py 见到 prefer-dynamic 才打包 dylib）
export RUSTFLAGS="-C prefer-dynamic"
# 与其它服务共用机器时限制资源（可选；不加则用默认并行度）
export CARGO_BUILD_JOBS=2

python3 packaging/android/build_apk.py --abi arm64-v8a --profile fast --beta
```

产物：`target/android/starling-beta-0.9.3-zh-cn.22-arm64-v8a.apk`
（文件名按 `VERSION_NAME` + ABI；APK 内部 `versionName` 为 `0.9.3-zh-cn.22-beta.4`，`versionCode` 22；按需改名，例如本分支发布时用 `starling-beta-0.9.3-zh-cn.22-beta.4.apk`）。

- `--profile fast`：**必须**，和 store 底库/模组库的 profile 一致；`quick` 只适合本地快速调试（store 库会不匹配）。
- `--beta`：测试版变体（独立包名/数据目录）；去掉则构建正式变体（会与官方/其他 Starling 包名冲突风险，且版本号不带 beta 后缀）。
- 首次全量构建耗时较长；增量构建（只改 gameplay/client 等）会快很多。构建很吃 CPU/内存，建议 `CARGO_BUILD_JOBS=2`，必要时 `nice -n 10`。
- `build_apk.py` 会在 `target/android/` 自动生成 debug keystore（`SUNRISE_ANDROID_KEYSTORE` 未设置时用调试签名）。发布/覆盖安装请自备签名：
  ```sh
  export SUNRISE_ANDROID_KEYSTORE=/path/to/your.jks
  export SUNRISE_ANDROID_KEY_ALIAS=your_alias
  export SUNRISE_ANDROID_STORE_PASSWORD=...
  export SUNRISE_ANDROID_KEY_PASSWORD=...
  ```
  **不要**把 keystore、密码、token 提交进仓库或打进源码包。

### 3.4 单纯构建（不编原生模组 / 非 arm64）
```sh
python3 packaging/android/build_apk.py --abi arm64-v8a --profile quick
```
这得到单库 APK，可用于汉化/界面测试；**不要**用它验证 Compile v2（`loads_store_builds()` 为假，旧的全游戏编译路径也不可用）。

### 3.5 改版本号 / 更新通道 / 品牌
- 版本号：`packaging/android/build_apk.py` 的 `VERSION_NAME`、`VERSION_CODE`、`beta` 后缀（`version_name()`）；同时改 `crates/sunrise-client/src/ha_launcher/update.rs` 的 `BUILD`、`VERSION`。
- 更新通道：`update.rs` 的 `STABLE_URL` / `BETA_URL`（当前指向本分支站点），以及 `packaging/android/build_apk.py` 的 `APPLICATION_ID`/变体表、`AndroidManifest` 应用名/图标等（`packaging/android/res`）。
- 发布测试版还需在你自己的站点放 `beta.json`（字段见 `update.rs` 顶部注释；`build` 要大于 APK 内置 `BUILD` 才会提示更新）。**不要**使用 Sunrise 官方的更新/登录/遥测/签名服务（见 §7）。
- 本分支的站点地址、仓库地址、版本行等公开标识见 §6；要改成你自己的，替换对应几处即可。

### 3.6 常见问题
- `stage` 报 git/commit 相关错误：源码包无 `.git`，先 `git init && git add -A && git commit`（§3.2）。
- `android_native_sdk.py` 报 `No module named tomllib` / 类型注解错误：Python 太旧，用 3.11+。
- Compile 一直报「无法连接 GitHub」：见 §5 网络部分；App 不信任系统/用户 CA，也不走系统 HTTP 代理。
- 启动闪退/加载器拒绝原生库：Rust 版本不是 1.99.1、不是 `-C prefer-dynamic` 分库、或 profile 不是 `fast`；清理后按 §3.2–§3.3 重来。
- 需要离线/无网络构建：首次构建会下载 Cargo 依赖与部分校验资源；之后可离线（依赖缓存、`SUNRISE_MINECRAFT_DIR`/`SUNRISE_SERVER_JAR` 见上游 README）。

---

## 4. 仓库结构（简）
```
crates/                  Rust 工作区：游戏、启动器、账号、模组系统、渲染、平台等
  starling-account/      Microsoft / Ely.by / LittleSkin 账号与 Yggdrasil 客户端
  starling-catalog/      模组目录（Registry/Catalog）客户端
  starling-platform/     语言资源（assets/lang/*.json）等平台资源
  sunrise-client/        启动器、标题/选项/账户/模组浏览器、平台接线；i18n_zh.rs 在此
  sunrise-client-gameplay/ 游戏内界面与玩法；starling/native_builds.rs（Compile）在此
  sunrise-client-render/ 渲染与 Options UI
  sunrise-gameplay/ 等   服务端/玩法/模拟/资源等（上游主体）
packaging/android/       Android 清单、Java 外壳、资源、prebuilt JRE、build_apk.py、构建服务说明
tools/                   构建/准备/校验/CI/测试工具（android_native_sdk.py、prebuilt_game.py 等）
docs/                    上游设计、构建、模组、排障文档
mods/ native-mods/       示例与内置模组
benchmarks/ research-lock.json  上游基准数据与版本锁
LICENSE LICENSING.md LICENSES/ THIRD_PARTY_NOTICES.md  许可与第三方声明
README.upstream.md       上游原版 README
```

---

## 5. 已知限制与注意事项

1. **非官方、仅 arm64**：本分支只在 `arm64-v8a`（Android 8+，AOSP 模拟器 + 真机 LittleSkin 登录）验证过；其它 ABI 未测试，也不支持 Compile v2。
2. **需要正版 Minecraft**：源码/APK 不含游戏文件；首次启动需联网从 Mojang 下载，或用你自己的正版 26.3 资源准备后导入。不要把 `.local/`、`.starling`、Minecraft jars/assets 放进仓库或分享。
3. **Compile v2 的网络与依赖**：
   - 流程依赖 **GitHub**（`starling-client/mod-builds` release 里的 `builds.json`、`mods-<build>/index.json`、库文件）与 **官方构建服务**（`https://starling-compile.starling-client.workers.dev`；见 `packaging/android/build-server.txt`）。
   - App 的 HTTPS 使用 **rustls + 内置 Mozilla 根证书**，不读取 Android 系统/用户证书库，也不遵循系统 HTTP 代理。**用本地 MITM 代理（自签 CA 证书等）无法让 App 访问 GitHub**；需要网络能直达真实 GitHub，或做不改 TLS 的隧道/镜像方案。
   - 某些网络（如中国大陆）到 `github.com` 主站或 `*.workers.dev` 可能被限速/阻断：此时会看到「无法连接 GitHub」或「无法连接构建服务器」的本地化提示；store 未收录的模组需要构建服务，被阻断时无法编译。
   - 模组与当前构建的 **模组 API** 必须兼容。`Villagefolk 1.0.4` 在 0.9.3（e8f7）上会报 `mod_api::Config*` / `register_configs` 等 API 不存在（store 中该构建也没有它的库）；这是模组/版本不匹配，不是本分支构建问题。e8f7 的 store 中已收录部分模组（如 Armor HUD、Sunny Evolution、ProjectE、TaCZ、Chunksmith Bridge 等），可用它们验证「从 store 下载库 → 下次启动生效」的成功路径（前提是 GitHub 可达）。
4. **LittleSkin**：无 2FA（表单只有服务器/账号/密码三个字段）；多角色需在 App 里选择；账号必须先在 LittleSkin 创建角色；LittleSkin 服务端/接口变化可能影响登录；本项目与 LittleSkin 无隶属关系。
5. **测试版通道**：`io.github.juanluci.horizonn.beta` / `StarlingBeta` 与正式版并存；更新地址指向本分支站点。尚未在公开渠道发布的构建不应当作稳定版分发。
6. **残留英文**：模组简介、编译器原始错误、部分第三方名称与少量边角文案仍为英文；补译位置见 §2.1。
7. **隐私**：本源码包已清理（§6）；但**自行构建的 APK** 里，Rust 编译器可能嵌入构建机的工具链/源码路径（例如 Rust 标准库安装路径、crate 源码路径）。若要把 APK 发给别人，建议在干净/通用路径下构建，或加 `-C remap-path-prefix=...`（可与 `-C prefer-dynamic` 一起放在 `RUSTFLAGS`），并在发布前用 `strings`/`grep` 检查 `lib*.so` 是否含本机用户名/路径。上游 `.local` 资源与任何签名密钥也绝不能分发。
8. **许可**：见 §7；对外发布构建前务必确认符合 PolyForm Shield + Sunrise Additional Terms 的 fork 条件。

---

## 6. 隐私与敏感信息清理（逐项核查结果）

### 6.1 扫描范围与结论
- 扫描了全部 18,635 个文件：文本源码/配置/文档/JSON/benchmark/测试夹具；所有二进制的可打印字符串（`.so`、`.jar`、`.ttf`、图片等）；所有压缩包内部成员（预构建 JRE `jre25-android-arm64.tar.xz`、`tools/ci/vendor/pyyaml-6.0.3.zip`、deflate gzip 夹具、mod SDK/发布测试的 tar.xz/zip 等）；PNG/JPEG 元数据（`tEXt`/`iTXt`/`zTXt`/`eXIf`、APP/COM 段）；zip 条目名与元数据。
- **没有发现任何真实凭据**：无 GitHub token（`ghp_`/`gho_`/`ghu_`/`ghs_`/`ghr_`/`github_pat_`）、OpenAI/DeepSeek/Anthropic 等 `sk-` 密钥、AWS/Azure/GCP/Google API key、Slack/Stripe/SendGrid/npm/PyPI token、Cloudflare/R2 token、JWT、SSH/OpenSSH/PEM/PKCS 私钥、keystore（`.jks`/`.p12`/`.keystore`）、`.env`/`.npmrc`/`.netrc`/`.pypirc`/`.git-credentials`、账号 Cookie/会话或 `accounts.json`。
- 源码里所有“像凭据”的字符串都是**测试夹具、占位或公开常量**，例如：`https://user:secret@builds.example.com`、`http://user:pass@proxy.local:3128`、`authorization: bearer fake-microsoft-token`、`refresh_token: "private-refresh"`、`token = "a-token-for-the-discord-bot"`、`TOKEN = 'the-moderation-bots-token'`、`SECRET_KEY = "starling-account"`（Android Keystore 的密钥别名）。`.github/workflows/` 只出现 `secrets.*` 的名称，没有值；README 的签名环境变量是 `...` / `/path/to/your.jks` 占位。
- 构建脚本的调试签名（`horizon-debug` / `android`，自动生成 `target/android/debug.keystore`）是上游公开的测试 key，不是发布签名；本包不含任何 `.jks`、发布密钥或签名密码。
- 本机/内网信息：**无**构建机用户名或路径（`/Users/<本机用户>`、`O:\…`、工作区路径）、本机代理地址/自签 CA 证书、本机内网 IP、本分支开发脚本/测试记录/日志。`_work` 开发目录、`target/`、`.local/`（Minecraft 准备资源）、APK、keystore 均未打包。
- 账号/隐私数据：无 LittleSkin/Microsoft/Ely.by 账号、UUID、token、皮肤缓存、世界存档或游戏截图；LittleSkin 测试只用本地 mock 服务与 `user@example.com` 等假数据。
- 图片：`docs/media` 截图抽查为通用演示画面（`Alex`、`Player29019` 等示例名；启动器/版本/多人/设置页）；PNG/JPEG 无 EXIF/XMP/文本元数据；`benchmarks/` 截图为游戏场景。没有本机屏幕截图，也没有含真实账号/服务器地址的图片。
- 压缩包内部：预构建 JRE 仅含 OpenJDK 第三方许可联系人邮箱（公开）与上游 JDK 构建路径（`/home/stax` 等）；`libterracotta.so` 含上游 CI 路径 `/home/runner` 与 `appro@openssl.org`（OpenSSL 许可证联系人，公开）；其余夹具/归档无凭据。**这两个预构建二进制为构建所需，未修改**，详见 §6.2。

### 6.2 已替换/移除的隐私内容
1. **本分支构建机相关**：无（原本就不在源码树内；开发脚本、本地代理/证书、`_work`、`target/`、`.local/`、签名 keystore 均未打包）。
2. **上游作者/维护者的真实主机与私有基础设施**（与构建/运行无关，统一替换为占位符/通用描述；共涉及 24 个文档/脚本/基准数据/CI 配置文件）：真实主机名与 Mac runner 标签 → `desktop-host` / `mac-mini-runner`；本机用户名路径 → `/Users/user`、`/home/user`；SSH 用户名/目标 → `ssh ci@ci-host` 等占位；`tools/remote.sh` 的默认主机/用户改为 `REMOTE_HOST` / `REMOTE_USER`（默认 `ci-host` / `runner`）；`tools/parity_hosts.json` 的 SSH 目标改为 `mac-runner` / `desktop-runner` / `ci@ci-host`，注释去掉私人主机名与地点；个人容器镜像域名 → `registry.example.invalid`；`docs/ci-runners.md`、`docs/parity-workflow.md`、`benchmarks/` 的 `host` 字段、`.github/actionlint.yaml`、CI 配置中的相关注释同步；部分上游运营性个人姓名改为 “the maintainer”（其余公开署名保留，见 §6.3）。
   - 说明：上游 CI 的功能性标签/变量（如 `playsunrise-*`、`dyna-*`、`sunrise-*`、`DYNA_CI_SELF_HOSTED`）、`tools/parity_hosts.json` 的主机键名（`macmini`/`desktop`/`playsunrise`，被工具与测试使用）、benchmark 硬件型号（`macmini` 等）保留，否则上游工具/测试/工作流会失配；它们只是公开的产品/硬件/标签名，不含私密地址或凭据。
3. **上游预构建二进制**（`packaging/android/prebuilt/jre25-android-arm64.tar.xz`、`.../arm64-v8a/libterracotta.so`）：构建需要，保留原样。内含上游构建路径（`/home/runner`、`/home/stax` 等）与第三方许可证作者邮箱（OpenSSL、OpenJDK legal 等）；属公开上游构件与法律声明，不是本机、本仓库或账号数据。若要彻底去掉这些字符串，需要自行重编 JRE/terracotta，并在 README 记录替换方式。
4. **法律声明/公开治理信息，按许可要求保留**：`LICENSE`、`LICENSING.md`、`THIRD_PARTY_NOTICES.md`、`LICENSES/`、`GOVERNANCE.md`、`.github/council.txt`、各语言文件里的版权人姓名、邮箱、贡献者署名；`third_party/` 里第三方 crate 的作者邮箱；测试夹具里的假邮箱（`example.com`/`example.invalid`）和假 IP/假主机（`192.168.1.x`、`/home/a`、`/Users/ana` 等）。

### 6.3 保留的公开项目信息（可能仍可识别）
- **汉化分支公开身份**（功能与署名用，未改）：`wenrongxx`（启动器版本行 `… · wenrongxx 汉化版`、仓库链接 `https://github.com/wenrongxx/starling-zh-cn`、更新站点 `https://starling.wenrongxx.top/`、README 链接）。
  - 如果你希望匿名分享，用同批提供的 **`starling-0.9.3-zh-cn-src-neutral.zip`**：该版本把版本行改为 `… · 汉化版`，仓库链接改指上游 Sunrise，更新地址改为占位 `https://starling.example.invalid/…`，并去掉 README 中的作者/站点/仓库；其余清理相同。**匿名版只适合作为源码分享/审查，不能直接当发布包**（自动更新会失败，发布前请换成你的仓库/站点/更新地址）。
  - 或自行修改以下位置（主版本）：
    | 位置 | 内容 | 作用 |
    | --- | --- | --- |
    | `crates/sunrise-client/src/ha_launcher/launcher_pages.rs` | `"{} · wenrongxx 汉化版"` | 启动器版本行署名 |
    | `crates/sunrise-client/src/ha_launcher/platform.rs` | `https://github.com/wenrongxx/starling-zh-cn` | 关于/链接入口 |
    | `crates/sunrise-client/src/ha_launcher/update.rs` | `STABLE_URL` / `BETA_URL`（`https://starling.wenrongxx.top/...`）及兜底 URL | 自动更新通道 |
    | `README.md` | 仓库/站点/致谢链接 | 文档 |
- 其他公开信息：上游产品域名（`playsunrise.net`、`littleskin.cn` 等）；上游维护者/贡献者的公开姓名与 GitHub 用户名（`Ludovic`、`umceko`、`Dyna` 等，出现在文档、致谢、治理名单、测试与 CI 名称中）；上游公开的 Mod 商店/构建服务/仓库 URL（`github.com/starling-client/...`、`starling-client/mod-builds`、`starling-compile.starling-client.workers.dev`）。这些是公开项目/社区信息，不含私密地址、密钥或账号数据。
- 再次确认：**没有** API key、访问令牌、密码、私钥、keystore、Cookie、账号凭据或本机/内网信息；若你另有所指（例如希望连公开用户名/署名也全部去掉），请说明，我可按同一流程再出一版。

## 7. 许可与再分发（摘要，非法律意见）

- 本仓库是 **Sunrise** 的衍生作品：许可为 **PolyForm Shield License 1.0.0 + Sunrise Additional Terms 1.0**，见 [LICENSE](LICENSE)。早期来自 Horizon 及 ari 的分支部分为 **MIT**；第三方组件与导入代码见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 与 [LICENSES/](LICENSES/)；摘要见 [LICENSING.md](LICENSING.md)。
- **必须保留**：`LICENSE`、`LICENSING.md`、`THIRD_PARTY_NOTICES.md`、`LICENSES/`，以及 `Required Notice: Copyright The Sunrise contributors (https://github.com/sunrise-org/sunrise)`（在 `LICENSE` 顶部；分发源码或构建时都要让接收者拿到这些条款或链接）。
- **Fork 条件**（详见 LICENSE §3，摘要）：
  - 公开：fork 中属于 Sunrise 软件及其衍生部分（含你的改动）要以相同条款向所有人开放；**每个发布的构建**，从发布当天起免费公开完整对应源码、无需注册；
  - 免费：fork、其构建、更新与功能不收费、无广告、无付费解锁、无付费/早鸟层级；可放不打断的捐赠链接；
  - 身份：明确说明基于 Sunrise 并链接 `https://github.com/sunrise-org/sunrise`；不得使用 Sunrise 的 logo/图标作为自己的；不得使用 Sunrise 官方的登录、更新、遥测或签名服务（除非其公开政策允许）；名字含 “Sunrise” 时须标注 “unofficial”；
  - 下游同条款：接收者同样按 Shield + 附加条款获得授权，不能换成别的许可（原 MIT/第三方部分除外）。
- 不得把 Sunrise 代码拿去做闭源、收费、广告/付费变现的竞争产品；具体以 LICENSE 为准。
- **Minecraft**：本项目与 Mojang/Microsoft 无关；不分发游戏文件；游玩需自备正版 Java Edition 26.3，并遵守 Mojang 的 EULA/使用准则。
- 本源码包按原许可提供，**未更改许可**；对外发布前请自行核对是否满足上述条件。许可与合规问题请以 `LICENSE`、`LICENSING.md` 原文为准。

---

## 8. 致谢与链接

- **Starling**：JuanLuci（创始人）与 Vasysik（Horizon Android 创始人），及所有贡献者 — <https://github.com/starling-client/starling>
- **Sunrise**：Ludovic Marie 与 Sunrise 贡献者 — <https://github.com/sunrise-org/sunrise>
- **模组商店/构建服务**：`starling-client/mod-builds`、`starling-compile.starling-client.workers.dev`（上游基础设施）
- **LittleSkin**：皮肤站与 Yggdrasil/authlib-injector 接口 — <https://littleskin.cn/>（第三方，非本项目附属）
- **汉化分支**：`wenrongxx` — 仓库 <https://github.com/wenrongxx/starling-zh-cn>，站点 <https://starling.wenrongxx.top/>
- 上游完整、权威的架构与构建文档：见本包 `docs/`、`README.upstream.md`、`CONTRIBUTING.md`、`AGENTS.md`。

---

## 9. English notes (short)

This is an **unofficial Simplified Chinese localization fork** of Starling 0.9.3 (Android arm64, based on [Sunrise](https://github.com/sunrise-org/sunrise)). The snapshot corresponds to `0.9.3-zh-cn.22-beta.4` (build 61) and includes:
- Chinese localization of the launcher, game UI, setup, catalog, native-mod compile UI/errors (`crates/starling-platform/assets/lang/zh_cn.json`, `crates/sunrise-client/src/i18n_zh.rs`);
- LittleSkin / authlib-injector (Yggdrasil) sign-in with role selection and no 2FA field;
- Compile v2 UX fixes (Mods page refresh, localized card/status/errors, GitHub-vs-build-server error attribution);
- no local build paths, LAN IPs, local proxies/certificates, signing keys, account data, or Minecraft assets.

**Privacy/credentials audit:** all files (text, binary strings, archives-in-archive, image metadata and zip metadata) were scanned; no real API keys, tokens, passwords, private keys, keystores, cookies, account data, local paths, LAN/IPs, or private infrastructure remain. Upstream maintainers' real hostnames/SSH targets/private registry/location and local paths were replaced with placeholders; public licence notices, credits, governance handles, runner labels, fake test fixtures and prebuilt upstream binaries (which embed upstream build paths/third-party licence e-mails) are retained and listed in §6. The fork's public identity (`wenrongxx`, repo/site) is retained in this main package; the companion **`starling-0.9.3-zh-cn-src-neutral.zip`** replaces it with neutral placeholders (version line `汉化版`, upstream Sunrise link, `starling.example.invalid` update URLs) — for source sharing/review only, not a release build.

Build requirements: Rust **1.99.1** (`tools/ci/rust-version`) + `rust-src` + `aarch64-linux-android`, cargo-ndk (3.5.4 in upstream CI; the fork's `build_apk.py` also handles 4.x), Android SDK build-tools 35.0.0 / platform 36 / NDK 28.2.13676358, JDK 25, Python 3.11+, git and rsync. See §3 for the staged (`prebuilt_game.py stage --widen`, `android_native_sdk.py prepare`, `RUSTFLAGS="-C prefer-dynamic"`) build that Compile v2 needs.

Licence: **PolyForm Shield License 1.0.0 + Sunrise Additional Terms 1.0** (`LICENSE`). Parts derived from Horizon/ari are MIT; third-party notices are in `THIRD_PARTY_NOTICES.md` and `LICENSES/`. Forks must be open-source (full source public and free from each release), free of charge/ads/paywalls, state they are based on Sunrise and link to it, and must not use Sunrise's logo, sign-in, update, telemetry or signing services. Minecraft is not included; you need your own copy of Java Edition 26.3.

---

*本 README 随源码包提供；问题/改动请以实际代码与 `LICENSE` 原文为准。最后更新：2026-12-27。*
