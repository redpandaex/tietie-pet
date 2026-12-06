#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod companion;
mod duo_overlay;
mod keyboard_ui;
mod overlay;
mod platform;
mod sprites;
mod state;
mod tray;
mod typing_duo_overlay;

use std::path::PathBuf;

use gpui::{App, QuitMode};

use crate::state::AppState;

fn resolve_assets_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let next_to_exe = dir.join("assets");
        if next_to_exe.exists() {
            return next_to_exe;
        }
    }
    let cwd_assets = PathBuf::from("assets");
    if cwd_assets.exists() {
        return cwd_assets;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
}

fn create_application() -> gpui::Application {
    #[cfg(target_os = "windows")]
    {
        gpui::Application::with_platform(std::rc::Rc::new(
            gpui_windows::WindowsPlatform::new(false)
                .expect("failed to initialize Windows platform"),
        ))
    }

    #[cfg(not(target_os = "windows"))]
    {
        gpui_platform::application()
    }
}

fn main() {
    create_application()
        // 桌宠常驻系统托盘，关闭伴生面板或切换单/双熊时不退出进程
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx: &mut App| {
            let assets_root = resolve_assets_root();
            let app_state = match AppState::init(assets_root) {
                Ok(state) => state,
                Err(err) => {
                    eprintln!("初始化贴贴桌宠失败: {err:#}");
                    cx.quit();
                    return;
                }
            };
            cx.set_global(app_state);

            match tray::install_tray(cx) {
                Ok(tray) => {
                    cx.global_mut::<AppState>().tray = Some(tray);
                }
                Err(err) => {
                    eprintln!("创建系统托盘失败（仍继续启动浮窗）: {err}");
                }
            }

            state::sync_overlay_windows(cx);
            state::start_background_ticker(cx);

            println!("贴贴桌宠（Phase 1）已启动！");
            println!("- 左键轻点小熊：摸头开心 / 连续戳生气");
            println!("- 左键拖动小熊：拎起挣扎，拖到一起自动触发「双熊贴贴抱抱」合体演出");
            println!("- 投喂草莓蛋糕：双熊同屏下触发「一起分草莓蛋糕」专属演出");
            println!("- 右键小熊或左键托盘图标：打开暖奶油伴生面板（含番茄钟/喝水提醒/实时缩放）");
        });
}
