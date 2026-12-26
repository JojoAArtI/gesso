use crate::{failed, wide};
use gesso_api::*;
use std::os::windows::process::CommandExt;
use windows::core::{w, Result, PCWSTR};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Power::{GetSystemPowerStatus, SetSuspendState, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

pub fn status() -> SystemStatus {
    SystemStatus { battery: battery(), network: Some(network()), volume: volume().ok() }
}

fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    // 128: no battery. 255: unknown.
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100)
        .then_some(Battery { percent: s.BatteryLifePercent, charging: s.ACLineStatus == 1 })
}

fn network() -> Network {
    let offline = Network { kind: NetworkKind::Offline, name: None, bars: None };
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else { return offline };
    let wifi = profile.IsWlanConnectionProfile().unwrap_or(false);
    Network {
        kind: if wifi { NetworkKind::Wifi } else { NetworkKind::Wired },
        name: profile.ProfileName().ok().map(|n| n.to_string()).filter(|n| !n.is_empty()),
        bars: profile.GetSignalBars().and_then(|b| b.Value()).ok().filter(|_| wifi),
    }
}

/// Looked up every time, because plugging in headphones changes the answer.
fn endpoint() -> Result<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)
    }
}

fn volume() -> Result<Volume> {
    let e = endpoint()?;
    unsafe {
        Ok(Volume {
            percent: (e.GetMasterVolumeLevelScalar()? * 100.0).round() as u8,
            muted: e.GetMute()?.as_bool(),
        })
    }
}

pub fn set_volume(percent: u8) -> Result<()> {
    unsafe { endpoint()?.SetMasterVolumeLevelScalar(percent as f32 / 100.0, std::ptr::null()) }
}

pub fn set_muted(muted: bool) -> Result<()> {
    unsafe { endpoint()?.SetMute(muted, std::ptr::null()) }
}

#[derive(Default)]
pub struct CpuMeter {
    idle: u64,
    total: u64,
}

impl CpuMeter {
    pub fn metrics(&mut self) -> Result<Metrics> {
        let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        let (mut idle, mut kernel, mut user) = Default::default();
        let mut memory =
            MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user))?;
            GlobalMemoryStatusEx(&mut memory)?;
        }
        // Kernel time already includes idle time.
        let (idle, total) = (ticks(idle), ticks(kernel) + ticks(user));
        let (d_idle, d_total) = (idle.saturating_sub(self.idle), total.saturating_sub(self.total));
        *self = Self { idle, total };
        let mb = 1024 * 1024;
        Ok(Metrics {
            cpu_percent: (100 * d_total.saturating_sub(d_idle)).checked_div(d_total).unwrap_or(0) as u8,
            memory_percent: memory.dwMemoryLoad as u8,
            memory_used_mb: (memory.ullTotalPhys - memory.ullAvailPhys) / mb,
            memory_total_mb: memory.ullTotalPhys / mb,
        })
    }
}

pub fn dark() -> bool {
    let mut light = 1u32;
    let mut size = 4u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut light as *mut _ as *mut _),
            Some(&mut size),
        );
    }
    light == 0
}

pub fn power(action: PowerAction) -> std::result::Result<(), ApiError> {
    // shutdown.exe asks for the privilege it needs, so we don't have to hold it.
    let shutdown = |flag: &str| {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        std::process::Command::new(format!(r"{root}\System32\shutdown.exe"))
            .args([flag, "/t", "0"])
            .creation_flags(0x0800_0000) // no console window
            .spawn()
            .map(drop)
            .map_err(ApiError::failed)
    };
    match action {
        PowerAction::Lock => unsafe { LockWorkStation() }.map_err(failed),
        PowerAction::Sleep => {
            // This returns when the PC wakes up, so don't wait for it.
            std::thread::spawn(|| unsafe { SetSuspendState(false, false, false) });
            Ok(())
        }
        PowerAction::Restart => shutdown("/r"),
        PowerAction::Shutdown => shutdown("/s"),
    }
}

pub fn set_autostart(on: bool) -> std::result::Result<(), ApiError> {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    unsafe {
        if on {
            let exe = std::env::current_exe().map_err(ApiError::failed)?;
            let command = wide(&format!("\"{}\"", exe.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                w!("Gesso"),
                REG_SZ.0,
                Some(PCWSTR(command.as_ptr()).0 as *const _),
                (command.len() * 2) as u32,
            )
            .ok()
            .map_err(failed)
        } else {
            // Already gone is fine.
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, w!("Gesso"));
            Ok(())
        }
    }
}
