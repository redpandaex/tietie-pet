# tietie-pet（贴贴桌宠 / 一二布布·贴贴）

离线优先、极简轻量、原生质感的 **Windows 11 桌面双熊桌宠**（Rust + GPUI）。

- **主角**：**一二（白熊）** 与 **布布（棕熊）**
- **架构**：Cargo Workspace 解耦设计（`tietie-core` / `tietie-memory` / `tietie-assets` / `tietie-app` / 可选 `tietie-agent`）
- **UI & 系统底座**：`gpui-ce 0.3`（DirectX / DirectComposition 透明无边框置顶浮窗）+ `gpui-tray 0.3`（原生 Win32 托盘菜单）+ Win32 平台适配（`WS_EX_TRANSPARENT` 一键防打扰鼠标穿透、`SetWindowPos` 平滑移动、任务栏工作区自适应）

## 快速启动（Phase 0）

```powershell
# 运行全套单元测试
cargo test --workspace

# 启动贴贴桌宠（一二 & 布布透明浮窗 + 系统托盘）
cargo run -p tietie-app
```

## Phase 0 交互说明

- **左键轻点小熊**：摸头开心冒爱心（连续快速戳 5 次触发鼓嘴生气）
- **左键按住拖动**：拎起挣扎，松手后受重力自由落体并 Q 弹（Squash & Stretch）着陆在任务栏上沿
- **右键小熊 / 左键托盘图标**：打开或激活**伴生面板**（查看四维状态、羁绊等级、快速控制开关）
- **右键托盘图标**：一键开启/关闭「防打扰鼠标穿透模式」、暂停/恢复自由漫步、切换「双熊同屏 / 只要一二 / 只要布布」、投喂珍珠奶茶、复位到任务栏上方、退出应用

## 美术素材与 Codex 协作

- 精灵清单配置：[`assets/sprites.toml`](assets/sprites.toml)（若尚未放入 PNG，将自动使用内置的程序化高清占位精灵）
- Phase 1 标准生图 Prompt 与动作帧清单：[`docs/phase1-sprite-prompts.md`](docs/phase1-sprite-prompts.md)
