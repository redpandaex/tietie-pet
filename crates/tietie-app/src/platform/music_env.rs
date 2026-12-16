//! Windows 11 系统音乐踩点律动（WASAPI Loopback + WinRT SMTC）与桌面环境共鸣监控器。
//!
//! 隐私与功耗红线：
//! - WASAPI Loopback 仅读取扬声器/耳机输出端能量与 8 段频谱，**绝不访问麦克风**；
//! - 前景进程感知仅读取可执行文件名（如 `code.exe` / `wemeetapp.exe`），**绝不读取窗口标题或任何输入内容**；
//! - 关闭开关时自动停采并进入低功耗休眠，几乎零 CPU 占用。

use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tietie_core::{
    AppCategory, BeatAnalyzer, DesktopEnvSnapshot, MusicBeatSnapshot, OverheatTracker,
};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::{
    GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{GUID, PWSTR};

const WAVE_FORMAT_PCM_TAG: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x0000_0003_0000_0010_8000_00aa_0038_9b71);
const KSDATAFORMAT_SUBTYPE_PCM: GUID =
    GUID::from_u128(0x0000_0001_0000_0010_8000_00aa_0038_9b71);

struct SharedMonitor {
    music_enabled: AtomicBool,
    env_enabled: AtomicBool,
    music: Mutex<MusicBeatSnapshot>,
    env: Mutex<DesktopEnvSnapshot>,
}

/// 跨线程安全的系统音乐律动与环境状态监视器。
#[derive(Clone)]
pub struct MusicEnvMonitor {
    shared: Arc<SharedMonitor>,
}

impl MusicEnvMonitor {
    pub fn start(music_enabled: bool, env_enabled: bool) -> Self {
        let shared = Arc::new(SharedMonitor {
            music_enabled: AtomicBool::new(music_enabled),
            env_enabled: AtomicBool::new(env_enabled),
            music: Mutex::new(MusicBeatSnapshot::default()),
            env: Mutex::new(DesktopEnvSnapshot::default()),
        });

        let audio_shared = shared.clone();
        let _ = thread::Builder::new()
            .name("tietie-wasapi-loopback".into())
            .spawn(move || run_wasapi_loop(audio_shared));

        let env_shared = shared.clone();
        let _ = thread::Builder::new()
            .name("tietie-env-smtc".into())
            .spawn(move || run_env_and_smtc_loop(env_shared));

        Self { shared }
    }

    pub fn set_music_enabled(&self, enabled: bool) {
        self.shared.music_enabled.store(enabled, Ordering::Relaxed);
        if !enabled && let Ok(mut guard) = self.shared.music.lock() {
            *guard = MusicBeatSnapshot::default();
        }
    }

    pub fn set_env_enabled(&self, enabled: bool) {
        self.shared.env_enabled.store(enabled, Ordering::Relaxed);
        if !enabled && let Ok(mut guard) = self.shared.env.lock() {
            *guard = DesktopEnvSnapshot::default();
        }
    }

    pub fn music_snapshot(&self) -> MusicBeatSnapshot {
        self.shared
            .music
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn env_snapshot(&self) -> DesktopEnvSnapshot {
        self.shared.env.lock().map(|g| *g).unwrap_or_default()
    }
}

#[derive(Clone, Copy)]
enum SampleKind {
    F32,
    I16,
    I32,
}

struct LoopbackStream {
    audio_client: IAudioClient,
    capture_client: IAudioCaptureClient,
    sample_rate: u32,
    channels: usize,
    sample_kind: SampleKind,
}

impl Drop for LoopbackStream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.audio_client.Stop();
        }
    }
}

fn open_default_loopback() -> Option<LoopbackStream> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .ok()?;
        let audio_client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
        let pwfx = audio_client.GetMixFormat().ok()?;
        if pwfx.is_null() {
            return None;
        }
        let fmt = *pwfx;
        let sample_rate = fmt.nSamplesPerSec;
        let channels = (fmt.nChannels as usize).max(1);
        let sample_kind = detect_sample_kind(pwfx);

        // 40ms 环形缓冲（单位 100ns）
        let init_res = audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            400_000,
            0,
            pwfx,
            None,
        );
        CoTaskMemFree(Some(pwfx as *const _));
        init_res.ok()?;

        let capture_client: IAudioCaptureClient = audio_client.GetService().ok()?;
        audio_client.Start().ok()?;
        Some(LoopbackStream {
            audio_client,
            capture_client,
            sample_rate,
            channels,
            sample_kind,
        })
    }
}

unsafe fn detect_sample_kind(pwfx: *const WAVEFORMATEX) -> SampleKind {
    let fmt = unsafe { *pwfx };
    match fmt.wFormatTag {
        WAVE_FORMAT_IEEE_FLOAT_TAG => SampleKind::F32,
        WAVE_FORMAT_PCM_TAG => {
            if fmt.wBitsPerSample >= 24 {
                SampleKind::I32
            } else {
                SampleKind::I16
            }
        }
        WAVE_FORMAT_EXTENSIBLE_TAG => {
            let ext = unsafe { *(pwfx as *const WAVEFORMATEXTENSIBLE) };
            let sub = ext.SubFormat;
            if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
                SampleKind::F32
            } else if sub == KSDATAFORMAT_SUBTYPE_PCM && fmt.wBitsPerSample >= 24 {
                SampleKind::I32
            } else {
                SampleKind::I16
            }
        }
        _ => SampleKind::F32,
    }
}

fn run_wasapi_loop(shared: Arc<SharedMonitor>) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut mono_scratch: Vec<f32> = Vec::with_capacity(2048);

    loop {
        if !shared.music_enabled.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(250));
            continue;
        }

        let Some(stream) = open_default_loopback() else {
            thread::sleep(Duration::from_millis(1500));
            continue;
        };
        let mut analyzer = BeatAnalyzer::new(stream.sample_rate);
        let mut last_tick = Instant::now();

        loop {
            if !shared.music_enabled.load(Ordering::Relaxed) {
                break;
            }
            let now = Instant::now();
            let dt = now.duration_since(last_tick).as_secs_f32();
            last_tick = now;

            let mut got_audio = false;
            let mut device_failed = false;

            loop {
                let packet_frames = match unsafe { stream.capture_client.GetNextPacketSize() } {
                    Ok(n) => n,
                    Err(_) => {
                        device_failed = true;
                        break;
                    }
                };
                if packet_frames == 0 {
                    break;
                }

                let mut data_ptr = ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;
                if unsafe {
                    stream.capture_client.GetBuffer(
                        &mut data_ptr,
                        &mut num_frames,
                        &mut flags,
                        None,
                        None,
                    )
                }
                .is_err()
                {
                    device_failed = true;
                    break;
                }

                let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0
                    || data_ptr.is_null()
                    || num_frames == 0;
                if !silent {
                    got_audio = true;
                    mono_scratch.clear();
                    decode_to_mono(
                        data_ptr,
                        num_frames as usize,
                        stream.channels,
                        stream.sample_kind,
                        &mut mono_scratch,
                    );
                    analyzer.push_mono_samples(&mono_scratch);
                }

                let _ = unsafe { stream.capture_client.ReleaseBuffer(num_frames) };
            }

            if device_failed {
                break;
            }

            if !got_audio {
                analyzer.advance_silence(dt);
            }

            if let Ok(mut guard) = shared.music.lock() {
                analyzer.fill_snapshot(&mut guard);
            }

            thread::sleep(Duration::from_millis(16));
        }

        drop(stream);
        thread::sleep(Duration::from_millis(800));
    }
}

fn decode_to_mono(
    data_ptr: *const u8,
    frames: usize,
    channels: usize,
    kind: SampleKind,
    out: &mut Vec<f32>,
) {
    let ch = channels.max(1);
    let inv_ch = 1.0 / ch as f32;
    out.reserve(frames);
    match kind {
        SampleKind::F32 => {
            let slice =
                unsafe { std::slice::from_raw_parts(data_ptr as *const f32, frames * ch) };
            for frame in slice.chunks_exact(ch) {
                let mut sum = 0.0f32;
                for &s in frame {
                    sum += s;
                }
                out.push(sum * inv_ch);
            }
        }
        SampleKind::I16 => {
            let slice =
                unsafe { std::slice::from_raw_parts(data_ptr as *const i16, frames * ch) };
            for frame in slice.chunks_exact(ch) {
                let mut sum = 0.0f32;
                for &s in frame {
                    sum += s as f32 / 32768.0;
                }
                out.push(sum * inv_ch);
            }
        }
        SampleKind::I32 => {
            let slice =
                unsafe { std::slice::from_raw_parts(data_ptr as *const i32, frames * ch) };
            for frame in slice.chunks_exact(ch) {
                let mut sum = 0.0f32;
                for &s in frame {
                    sum += s as f32 / 2_147_483_648.0;
                }
                out.push(sum * inv_ch);
            }
        }
    }
}

fn run_env_and_smtc_loop(shared: Arc<SharedMonitor>) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut prev_cpu = read_system_times();
    let mut overheat = OverheatTracker::default();
    let mut smtc_manager: Option<GlobalSystemMediaTransportControlsSessionManager> = None;

    loop {
        let want_music = shared.music_enabled.load(Ordering::Relaxed);
        let want_env = shared.env_enabled.load(Ordering::Relaxed);

        if want_env {
            let cur_cpu = read_system_times();
            let cpu_percent = match (prev_cpu, cur_cpu) {
                (Some(prev), Some(cur)) => compute_cpu_percent(prev, cur),
                _ => 0.0,
            };
            prev_cpu = cur_cpu;
            let overheating = overheat.update(cpu_percent, 2.0);
            let (battery_percent, battery_charging, low_battery) = read_battery_status();
            let foreground_category = read_foreground_category();

            if let Ok(mut guard) = shared.env.lock() {
                guard.cpu_percent = cpu_percent;
                guard.overheating = overheating;
                guard.battery_percent = battery_percent;
                guard.battery_charging = battery_charging;
                guard.low_battery = low_battery;
                guard.foreground_category = foreground_category;
            }
        }

        if want_music {
            if smtc_manager.is_none() {
                smtc_manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                    .ok()
                    .and_then(|op| op.join().ok());
            }
            let (title, artist, playing) = smtc_manager
                .as_ref()
                .and_then(read_smtc_track)
                .unwrap_or((None, None, false));
            if let Ok(mut guard) = shared.music.lock() {
                guard.track_title = title;
                guard.track_artist = artist;
                guard.media_playing = playing;
            }
        }

        thread::sleep(Duration::from_secs(2));
    }
}

fn read_smtc_track(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<(Option<String>, Option<String>, bool)> {
    let session = manager.GetCurrentSession().ok()?;
    let playback = session.GetPlaybackInfo().ok()?;
    let status = playback.PlaybackStatus().ok()?;
    let playing = status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = props
        .Title()
        .ok()
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());
    let artist = props
        .Artist()
        .ok()
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());
    Some((title, artist, playing))
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_system_times() -> Option<(u64, u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some((
        filetime_to_u64(idle),
        filetime_to_u64(kernel),
        filetime_to_u64(user),
    ))
}

fn compute_cpu_percent(prev: (u64, u64, u64), cur: (u64, u64, u64)) -> f32 {
    let idle = cur.0.saturating_sub(prev.0);
    let kernel = cur.1.saturating_sub(prev.1);
    let user = cur.2.saturating_sub(prev.2);
    let total = kernel.saturating_add(user);
    if total == 0 {
        return 0.0;
    }
    let busy = total.saturating_sub(idle);
    ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
}

fn read_battery_status() -> (Option<u8>, bool, bool) {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return (None, true, false);
    }
    // 128 = No system battery; 255 = Unknown
    if (status.BatteryFlag & 128) != 0 || status.BatteryLifePercent == 255 {
        return (None, true, false);
    }
    let pct = status.BatteryLifePercent.min(100);
    let charging = status.ACLineStatus == 1;
    let low = !charging && pct <= 20;
    (Some(pct), charging, low)
}

fn read_foreground_category() -> AppCategory {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return AppCategory::Normal;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 || pid == std::process::id() {
        return AppCategory::Normal;
    }
    let Ok(proc_handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return AppCategory::Normal;
    };
    let mut buf = [0u16; 260];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(proc_handle);
    }
    if !ok || len == 0 {
        return AppCategory::Normal;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    let exe = path.rsplit(['\\', '/']).next().unwrap_or("");
    AppCategory::classify_exe(exe)
}
