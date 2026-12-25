# OhMyLockScreen — Windows 伪锁屏（Muse 冷中性风格设置界面 + 两态锁屏）

一个盖在所有窗口最上面的全屏“假锁屏”，外加一个 Muse 风格的设置窗口。
界面采用 **Muse 冷中性（2026-12-24）** 设计：浅色底 `#FCFCFC / #F3F4F6`、纯白卡片 `#FFFFFF`、灰色控件 `#E9EAEC`、浅蓝容器 `#CAE5FF`、功能强调蓝 `#0063D2`（只做小面积点缀）、近黑主文字 `#131313`、次级灰 `#8A8D91`、细分隔 `#E5E6E8`、轨道 `#ECECEC`；无暖米白/陶土色、无塑料渐变和重阴影。锁屏作为深色态使用同源冷近黑底 + 冷灰表面 + 亮文字 + 同一支功能蓝。
Windows 本身**没有锁、也没有被挂起**——底下所有程序、声音、下载、Cindy 任务都照常运行。

- 双击 `OhMyLockScreen.exe` → 打开**设置界面**（左侧导航 + 卡片）
- 点“立即进入伪锁屏”（或命令行 `--lock`）→ 进入锁屏
- **紧急退出：Ctrl + Alt + Shift + Q**（写死在代码里，不读配置、不需要密码，改不掉）

> 它不是安全锁：任何人碰到键盘鼠标都能退出，这恰恰是安全兜底的设计。
> 真要保护数据，请用 **Win + L**。

| 设置界面（Muse 冷中性） | 静默态 | 唤醒态 |
| --- | --- | --- |
| ![设置](screenshots/muse-2026-12/settings-appearance.png) | ![静默](screenshots/muse-2026-12/01-lock-silent.png) | ![唤醒](screenshots/muse-2026-12/02-lock-awake.png) |

更多截图在 `screenshots/muse-2026-12/`：

- 锁屏：`01-lock-silent.png`（静默）、`02-lock-awake.png`（唤醒 + 自定义头像）、`03-wrong-password.png`（密码错误）、`04-lock-typed.png`（已输入 4 位）、`05-lock-awake-fallback-avatar.png`（无头像回退首字母）、`06-lock-fallback-bg.png`（壁纸缺失回退冷灰底）
- 设置界面：`settings-appearance.png`（外观/裁剪圆形预览）、`settings-account.png`（账户）、`settings-hotkey.png`（快捷键）、`settings-behavior.png`（行为）、`settings-about.png`（关于）

动效：进入 280ms / 退出 180ms，统一 `cubic-bezier(0.2, 0, 0, 1)` 减速曲线（`state::muse_ease`，精确数值求解，无过冲）、无列表 stagger；登录区淡入时从下方约 16px 处上浮；设置界面页面切换 220ms 淡入 + 轻微上移，开关/指示器才用阻尼比 0.85 的弹簧（`toggle_spring`），弹窗提示淡入位移。锁屏配色：文字 `#F5F6F7` / 次级 `#AAADB2`、功能蓝 `#0063D2`（提交箭头圆钮、光标、聚焦细描边）、密码框 `#E9EAEC` 胶囊 + 近黑圆点 `#131313`、名字白色小胶囊 + 近黑字；自定义壁纸叠加冷色近黑暗角遮罩，无壁纸时回退冷灰 `#0E0F11` 纯色渐变。验证脚本的颜色探针已同步改为新的强调蓝 `#0063D2` 与圆点色 `#131313`。

自定义头像圆形裁切（示例图片 `assets\sample-avatar.png`）与不同裁剪位置：

| 裁剪 A | 裁剪 B |
| --- | --- |
| ![裁剪A](screenshots/14-lock-avatar-a.png) | ![裁剪B](screenshots/14-lock-avatar-b.png) |

## 快速开始

1. 双击 `OhMyLockScreen.exe`，打开设置窗口。
2. 默认密码 **1234**（配置文件里只存加盐哈希）。
3. 想改密码：左侧“账户”→ 填两次新密码 → 右下角“保存设置”。
4. 点“立即进入伪锁屏”测试：**刚进去是静默态**（只有壁纸/时钟），按任意键或点一下鼠标 → 淡入登录区。
5. 输入正确密码 + 回车（或点密码框右侧箭头）→ 淡出回到桌面。
6. 想立刻退出：**Ctrl + Alt + Shift + Q**。

## 锁屏的两态

- **静默态（默认）**：只显示壁纸、大时钟、日期。没有头像、用户名、密码框。
- **唤醒态**：点击（左/右/中键）/ 滚轮 / 任意按键 → 登录区在约 0.32 秒内淡入。
  **鼠标只是移动不唤醒**（鼠标划过屏幕、桌面宠物或其它程序挪光标都不会把登录框弹出来），必须真的点一下或按键。
  按键唤醒走**全局键盘钩子**，不依赖窗口焦点：焦点被别的程序抢走、或被全屏程序压住时，照样能唤醒。
- **空格不进密码**：空格在锁屏里只负责唤醒，任何时候按都不会占密码位（不会多出一个圆点），所以密码不支持空格；设置界面保存含空格的密码会提示。
- **唤醒的那一下按键不进密码**：习惯用字母/数字唤醒时，唤醒它的那个字符也不会变成密码的第一位。
- **自动回退**：唤醒后 `awakeTimeoutSeconds` 秒（默认 15）没有任何操作 → 登录区淡出，回到静默。
  设为 `0` 表示永不自动回退。
- 进锁屏时永远是静默态。
- **静默态不接受密码输入**：键盘不会用来“盲打绕过”登录框，必须先唤醒。
- **回静默时清空输入**：半截密码、错误提示、抖动状态都会清掉——下一个人唤醒时看不到上一个人输了几位，也无法用回车替他试。

静默态和唤醒态的时钟位置保持一致（避免跳动），只是登录区淡入淡出。

绘制是**双缓冲**的：状态一变就把整帧画进内存位图（只在 tick 里 dirty 时渲染），WM_PAINT / WM_PRINT 都只做一次 BitBlt；光标只在“已唤醒且密码框里有字”时按脏区刷新，时钟只在分钟变化时重绘。所以静默/唤醒界面不会闪，截图和屏幕也永远一致。
空闲时定时器自动降到 500ms（唤醒态 100ms、淡入淡出 16ms），实测静默态 CPU 约 **0.06%（整机 16 核）≈ 1% 单核**。

## 设置界面（Muse 冷中性风格）

左边是 220px 导航栏（外观 / 账户 / 快捷键 / 行为 / 关于，选中项浅蓝 `#CAE5FF` 胶囊 + 功能蓝图标），右边一次只显示一个分类的圆角卡片（圆角 18dp、白底、克制的细边与极轻阴影），页面切换 220ms 淡入上移，不再硬切。

- **外观**：壁纸（浏览… / 清除 / 缩略图）、头像（浏览… / 清除 / 圆形预览 + 缩放/水平/垂直三个滑块实时更新）、锁屏显示（24 小时制、右下角提示、只遮主屏）
- **账户**：用户名、新密码 + 确认密码、显示/隐藏开关、密码框提示文字
- **快捷键**：当前组合 + “重新设置”（按键即录制）、固定逃生门说明、其他退出方式
- **行为**：开机自启（读注册表真实状态）、唤醒后退回静默、错误次数上限、超限冷却、解锁淡出时长
- **关于**：版本、文件位置、隐私与安全说明

配色：设置底色 `#F3F4F6`，卡片 `#FFFFFF`，灰控件/输入框 `#E9EAEC`，浅蓝容器 `#CAE5FF`，功能强调蓝 `#0063D2` 只用于主按钮、选中导航与开关等小面积元素，文字 `#131313`，次级 `#8A8D91`，分隔 `#E5E6E8`；按钮与输入框大圆角胶囊化，开关是自绘胶囊滑块（阻尼 0.85 弹簧），保存成功/错误提示为淡入位移胶囊。

## 配置文件 config.json（v2）

和 exe 放在同一目录，设置界面保存时自动写入。锁屏是独立进程，**每次启动都会重新读这个文件**（没有缓存），所以保存后点“立即进入伪锁屏”用的就是新配置。

~~~json
{
  "version": 2,
  "username": "Cindy",
  "salt": "32 位十六进制随机盐",
  "passwordHash": "64 位十六进制 SHA-256",
  "wallpaper": "assets\\sample-wallpaper.jpg",
  "avatar": "",
  "hint": "",
  "maxAttempts": 5,
  "cooldownSeconds": 20,
  "awakeTimeoutSeconds": 15,
  "showEscapeHint": false,
  "clock24h": true,
  "fadeMs": 420,
  "primaryOnly": false,
  "hotkey": { "ctrl": true, "alt": true, "shift": true, "key": "Q" }
}
~~~

| 字段 | 含义 |
| --- | --- |
| `username` | 显示的用户名（没设头像时取首字母） |
| `salt` / `passwordHash` | 加盐 SHA-256：`sha256(salt_bytes ++ password)`，小写十六进制 |
| `wallpaper` | 壁纸路径，相对 exe 目录或绝对路径；空 = 渐变背景 |
| `avatar` | 头像图片路径；空 = 用用户名首字母；读不到会静默回退 |
| `avatarOffsetX / avatarOffsetY` | 圆形裁剪的水平/垂直位置，-1 = 贴左/上边，0 = 居中，1 = 贴右/下边 |
| `avatarZoom` | 裁剪缩放：1 = 刚好填满，2 = 放大两倍（1–4） |
| `hint` | 密码框下方提示文字，默认空（防窥） |
| `maxAttempts` / `cooldownSeconds` | 连续错误上限和冷却秒数（冷却只是等待，不会锁死） |
| `awakeTimeoutSeconds` | 唤醒后多少秒无操作回到静默；0 = 永不 |
| `showEscapeHint` | 右下角是否显示快捷键提示，默认 false（防窥） |
| `clock24h` | true = 24 小时制，false = 12 小时制 |
| `fadeMs` | 解锁淡出时长（毫秒） |
| `primaryOnly` | true = 只遮主显示器；false = 覆盖整个虚拟屏幕 |
| `hotkey` | 自定义紧急退出快捷键；不合法自动回退 Ctrl+Alt+Shift+Q |

### 旧配置的兼容

旧版本里的明文 `password` 字段会在启动时自动转成盐 + 哈希并写回新格式，明文不再保留。
配置缺失 / JSON 损坏 / 字段类型不对：都能启动（默认值 + 顶部橙色提示），不会“打不开也关不掉”。

## 头像

- 设置界面“外观 → 头像”里选图片（jpg/png/bmp/gif），保存后生效。
- 选好图后，右侧有**水平 / 垂直 / 缩放**三个滑块，左边是**圆形预览**（和锁屏同一套裁剪参数，所见即所得）。
- 裁好的位置存进 `config.json` 的 `avatarOffsetX / avatarOffsetY / avatarZoom`。
- 锁屏里图片会被**居中裁成正方形 + 圆形遮罩**（GDI 椭圆裁剪），外面再描一圈细边。
- 文件不存在 / 格式不支持 / 读取失败 → 静默回退到用户名首字母，不会崩。

## 密码存储（请看完）

- 只保存 `salt` + `passwordHash`，不保存明文；算法是 SHA-256。
- 每次改密码都会换新盐，同一个密码不会得到同一个哈希。
- **但它不是“密码学上安全”的存储**：SHA-256 没有迭代/内存硬化（不是 Argon2/bcrypt/PBKDF2），拿到配置文件的人可以高速暴力破解。
- 所以：这个程序是“视觉遮挡 + 防手滑”，**不是安全锁**。

## 安全兜底（最重要）

这个程序会拦 Win 键、Alt+Tab、Alt+Esc、Alt+F4、Ctrl+Esc、Ctrl+Shift+Esc，所以准备了多道逃生门：

1. **Ctrl + Alt + Shift + Q** —— 写死在 `src/hook.rs`，不读配置、换密码也不影响。
2. **自定义紧急快捷键** —— 设置里录制，走同一条紧急退出。
3. **按住 Ctrl + Alt + Shift 约 2.5 秒** —— 定时器轮询，不依赖键盘钩子。
4. **连按两次紧急快捷键** —— 立即结束进程，不等淡出。
5. **Ctrl + Alt + Del → 任务管理器结束进程** —— 系统级界面，用户态钩子拦不住。
6. 配置丢失/损坏也能启动，默认密码 1234。

**它保护不了什么：** 防不了关机/重启、远程桌面、任务管理器；遮不住 Ctrl+Alt+Del 安全界面；Win 键被拦，所以 Win+L 按不出来（真要锁屏请用 Ctrl+Alt+Del → 锁定）；中文输入法密码建议改用字母数字。

## 命令行参数

~~~text
OhMyLockScreen.exe                 打开设置界面（默认）
OhMyLockScreen.exe --lock          直接进入伪锁屏（开机自启用这个）
OhMyLockScreen.exe --lock --quiet  验证用：窗口停在屏幕外、不抢焦点、钩子只挂不拦、不注册热键
OhMyLockScreen.exe --autostart on  开启开机自启（写注册表）
OhMyLockScreen.exe --autostart off 关闭开机自启（删注册表值）
OhMyLockScreen.exe --dump out.png  只渲染一帧静默态到 PNG，不接管屏幕
OhMyLockScreen.exe --dump out.png --awake   渲染唤醒态
OhMyLockScreen.exe --shot out.png  打开设置界面截图后自己关闭
~~~

## 构建

依赖 Rust（cargo/rustc）+ MinGW-w64（gcc/ld/windres）：
`windows = "0.58"`、`image = "0.25"`、`sha2 = "0.10"`、`ab_glyph = "0.2"`、`rfd = "0.15"`、`eframe = "0.29"`（glow + default_fonts）。

~~~powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
~~~

`build.ps1` 的查找顺序：环境变量 `OHMYLS_RUST_BIN` / `OHMYLS_MINGW_BIN` → PATH 里的 cargo/gcc → 本机便携工具链回退路径 → 都没有就明确报错。
`build.rs` 里的 `windres` 同样优先 PATH，其次 `OHMYLS_MINGW_BIN`，最后 `D:\environment\w64devkit\bin`。

## 测试

~~~powershell
cargo test --release      # 37 个单元测试
powershell -ExecutionPolicy Bypass -File .\tools\verify.ps1            # 端到端，默认 quiet 模式，不挡屏幕
powershell -ExecutionPolicy Bypass -File .\tools\verify.ps1 -Visible   # 验证真正的全屏置顶窗口（需要机器空闲）
~~~

单元测试：

- `config.rs`：缺失配置、JSON 截断/乱码/多余逗号、空密码与空 `passwordHash`、字段类型错误、转义往返、旧明文迁移、非法快捷键回退、SHA-256 参考值。
- `state.rs`：错误次数累加、冷却到期恢复、正确密码进入淡出、两次紧急退出（注入回调）、淡出进度；**Muse 冷中性动效**：`muse_ease` 拟合 `cubic-bezier(0.2, 0, 0, 1)` 且无过冲（进入 280ms / 退出 180ms）、开关弹簧轻微过冲后收敛、抖动为阻尼弹簧收敛；**静默/唤醒**：初始静默、唤醒淡入并封顶 1.0、超时淡出回静默、`awakeTimeoutSeconds = 0` 永不回退、静默态拒绝密码输入；回到静默时清空密码缓冲与错误提示；**唤醒键不进密码**：空格唤醒不产生字符、空格任何时刻都不占密码位、鼠标唤醒不吃首字符、Shift 等不产生字符的键不设防。
- `hook.rs`：紧急键“按一次只触发一次、松开后重新武装”；唤醒消息 50ms 节流。

`tools\verify.ps1` 默认用 quiet 模式（窗口停在屏幕外、钩子只挂不拦、不注册热键），不会遮挡或抢你的前台；要验证真正的全屏置顶界面用 `-Visible`（请在空闲时跑）。它会启动 `--lock`、抓窗口画面、注入消息，并检查：

唤醒/密码残留的判断不靠像素颜色：程序通过环境变量 `OHMYLS_STATE_FILE` 把 `awake / alpha / pwd` 长度写进一个临时文件，脚本直接读状态（头像圆环和密码框边框同色，纯像素判断会误报）。验证前会把 config.json 备份成 `config.json.verify-backup`，结束恢复；若上次被强杀，下次运行会先自动恢复。

~~~text
mode: quiet (off-screen, does not disturb the desktop)
[PASS] lock window created
[PASS] window size == full screen
[PASS] topmost+toolwindow+layered
[PASS] starts in silent state            avatar pixels=0
[PASS] silent frames stable x5           rounds=5 attempts=5 woke=0
[PASS] hook + hotkey registered          hook=passive (quiet)
[PASS] silent state ignores password
[PASS] wakes on key press                state awake=True, 180 px
[PASS] still locked after wrong password
[PASS] fade + exit after correct password
[PASS] space never takes a password slot  after wake pwd=0, typed=1, later space ignored
[PASS] emergency exit message
[PASS] WM_HOTKEY emergency path
[PASS] double emergency -> instant force exit
[PASS] auto sleep back to silent x5      R1..R5: awake=180 back=0
[PASS] sleep clears typed password x5    R1..R5: pwd 4->0, dots 116->0
[PASS] avatar crop offset changes picture  avatar region diff=1935
[PASS] starts without config.json
[PASS] starts with corrupt config.json
[PASS] wallpaper missing -> gradient fallback
[PASS] autostart registry on/off
[PASS] settings window opens             SKIP in quiet mode (use -Visible)
~~~

## 项目结构

~~~text
OhMyLocKScreen\
  OhMyLockScreen.exe          主程序（设置界面 + 锁屏两种模式）
  config.json                 v2 配置（哈希密码、头像、两态超时）
  assets\
    sample-wallpaper.jpg      示例壁纸
    sample-avatar.png         示例头像
    OhMyLockScreen.manifest   DPI 清单
    app.rc                    资源脚本
  src\
    main.rs                   入口、模式分发、窗口消息、静默/唤醒触发
    settings.rs               egui Muse 冷中性设置界面（导航 + 圆角卡片 + 胶囊开关）
    app.rs                    锁屏窗口：渲染、计时、头像、唤醒区图层
    state.rs                  纯状态机（静默/唤醒、次数、冷却、淡出），可单测
    ui.rs                     锁屏布局与绘制（静默只画时钟，唤醒淡入登录区）
    gfx.rs                    GDI 封装：DIB、字体、圆角、壁纸/头像、AlphaBlend
    hook.rs                   全局键盘钩子、紧急快捷键门控
    autostart.rs              注册表 Run 项读写
    config.rs                 v2 配置 + JSON 解析 + 加盐 SHA-256 + 单测
  build.rs / build.ps1        编译（工具链路径可配置）
  tools\verify.ps1            端到端验证
  screenshots\                验证截图
  README.md
~~~

运行时会在 exe 同目录追加 `runtime.log`（启动参数、字体选择、退出原因）。

## 注意事项

- 设置窗口用 eframe（OpenGL），需要可用的显卡驱动；设置窗口打不开时，`--lock` 仍可直接锁屏。
- 开机自启记录当前 exe 的绝对路径，移动/改名后需要重新勾选。
- 配置目录需要可写；不可写时会用默认值运行并在顶部提示。
