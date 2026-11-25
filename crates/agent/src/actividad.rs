pub struct Muestra {
    pub inactivo_seg: i64,
    pub bloqueada: bool,
}

#[cfg(windows)]
pub fn muestra() -> Option<Muestra> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` es una estructura valida con cbSize inicializado, como exige la API.
    let inactivo_ms = unsafe {
        if GetLastInputInfo(&mut info) == 0 {
            return None;
        }
        GetTickCount().wrapping_sub(info.dwTime)
    };
    Some(Muestra { inactivo_seg: (inactivo_ms / 1000) as i64, bloqueada: sesion_bloqueada() })
}

#[cfg(windows)]
fn sesion_bloqueada() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE,
        WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
    };

    let mut datos: *mut u16 = std::ptr::null_mut();
    let mut bytes = 0u32;
    // SAFETY: la API reserva `datos`; se lee solo si devolvio exito y el tamano alcanza, y se libera siempre.
    unsafe {
        let ok = WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut datos, &mut bytes);
        if ok == 0 || datos.is_null() {
            return false;
        }
        let completa = bytes as usize >= std::mem::size_of::<WTSINFOEXW>();
        let bloqueada = completa && (*(datos as *const WTSINFOEXW)).Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
        WTSFreeMemory(datos as _);
        bloqueada
    }
}

#[cfg(not(windows))]
pub fn muestra() -> Option<Muestra> {
    None
}
