use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
fn cpu() -> f64 { unsafe { let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4]; let [a, b, c, d] = &mut t; GetProcessTimes(GetCurrentProcess(), a, b, c, d); let v = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 10000.0; v(c) + v(d) } }
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(h, m, w, l) } }
fn info(w: i32, h: i32) -> BITMAPINFO { BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..Default::default() }, ..Default::default() } }
fn pump() { unsafe { let mut m = std::mem::zeroed(); while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); } } }
fn main() { unsafe {
    let name: Vec<u16> = "blit\0".encode_utf16().collect();
    let inst = GetModuleHandleW(std::ptr::null());
    let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: name.as_ptr(), ..std::mem::zeroed() };
    RegisterClassW(&class);
    let (w, h) = (GetSystemMetrics(0).min(2304), GetSystemMetrics(1).min(1536));
    let win = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), WS_POPUP | WS_VISIBLE, 0, 0, w, h, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
    pump();
    let dc = GetDC(win);
    println!("BLIT window {w}x{h}");
    let px = vec![0xFF204060u32; (w * h) as usize];
    let mut bits = std::ptr::null_mut();
    let mem = CreateCompatibleDC(dc);
    let whole = info(w, h);
    let dib = CreateDIBSection(dc, &whole, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    SelectObject(mem, dib);
    let canvas = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
    for strip in [70, 300, h] {
        for way in ["SetDIBitsToDevice", "BitBlt", "StretchDIBits"] {
            canvas.fill(0xFF406020);
            let (c, t) = (cpu(), Instant::now());
            for _ in 0..200 {
                let mut y = 0;
                while y < h {
                    let n = strip.min(h - y);
                    match way {
                        "BitBlt" => { BitBlt(dc, 0, y, w, n, mem, 0, 0, SRCCOPY); }
                        "StretchDIBits" => { let i = info(w, n); StretchDIBits(dc, 0, y, w, n, 0, 0, w, n, px.as_ptr().cast(), &i, DIB_RGB_COLORS, SRCCOPY); }
                        _ => { let i = info(w, n); SetDIBitsToDevice(dc, 0, y, w as u32, n as u32, 0, 0, 0, n as u32, px.as_ptr().cast(), &i, DIB_RGB_COLORS); }
                    }
                    y += n;
                }
                GdiFlush(); pump();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            println!("BLIT {way} strips of {strip}: {:.2} ms of processor per frame, {:.1} ms wall", (cpu() - c) / 200.0, t.elapsed().as_secs_f64() * 5.0);
        }
    }
} }
