//! Implementation of software buffering for Windows.
//!
//! This module converts the input buffer into a bitmap and then stretches it to the window.

use crate::backend_interface::*;
use crate::{Rect, SoftBufferError};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};

use std::cell::RefCell;
use std::io;
use std::marker::PhantomData;
use std::mem;
use std::num::{NonZeroI32, NonZeroU32};
use std::ptr::{self, NonNull};
use std::slice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::thread;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi;
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};

#[derive(Debug)]
struct Buffer {
    pixels: NonNull<u32>,
    width: NonZeroI32,
    height: NonZeroI32,
    presented: bool,
}

unsafe impl Send for Buffer {}

impl Drop for Buffer {
    fn drop(&mut self) {
        KEPT.with_borrow_mut(|kept| kept.retain(|buffer| *buffer != self.pixels));
        unsafe { VirtualFree(self.pixels.as_ptr().cast(), 0, MEM_RELEASE) };
    }
}

thread_local! {
    static KEPT: RefCell<Vec<NonNull<u32>>> = const { RefCell::new(Vec::new()) };
}

static HELD: AtomicBool = AtomicBool::new(false);

pub fn hand_back() {
    KEPT.with_borrow(|kept| {
        for pixels in kept {
            let mut region = MEMORY_BASIC_INFORMATION::default();
            let known = unsafe {
                VirtualQuery(pixels.as_ptr().cast(), &mut region, mem::size_of::<MEMORY_BASIC_INFORMATION>())
            };
            if known != 0 && region.State == MEM_COMMIT {
                unsafe { VirtualFree(pixels.as_ptr().cast(), region.RegionSize, MEM_DECOMMIT) };
            }
        }
    });
}

pub fn hold(held: bool) {
    HELD.store(held, Ordering::Relaxed);
}

impl Buffer {
    fn new(width: NonZeroI32, height: NonZeroI32) -> Result<Self, SoftBufferError> {
        let bytes = width.get() as usize * height.get() as usize * mem::size_of::<u32>();
        let pixels = unsafe { VirtualAlloc(ptr::null(), bytes, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
        let Some(pixels) = NonNull::new(pixels.cast::<u32>()) else {
            return Err(SoftBufferError::PlatformError(
                Some("No memory for the window".into()),
                Some(Box::new(io::Error::last_os_error())),
            ));
        };
        KEPT.with_borrow_mut(|kept| kept.push(pixels));
        Ok(Self {
            pixels,
            width,
            height,
            presented: false,
        })
    }

    fn take_back(&mut self) -> Result<(), SoftBufferError> {
        let bytes = self.width.get() as usize * self.height.get() as usize * mem::size_of::<u32>();
        let pixels = unsafe { VirtualAlloc(self.pixels.as_ptr().cast(), bytes, MEM_COMMIT, PAGE_READWRITE) };
        if pixels.is_null() {
            return Err(SoftBufferError::PlatformError(
                Some("No memory for the window".into()),
                Some(Box::new(io::Error::last_os_error())),
            ));
        }
        Ok(())
    }

    #[inline]
    fn pixels(&self) -> &[u32] {
        unsafe {
            slice::from_raw_parts(
                self.pixels.as_ptr(),
                i32::from(self.width) as usize * i32::from(self.height) as usize,
            )
        }
    }

    #[inline]
    fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe {
            slice::from_raw_parts_mut(
                self.pixels.as_ptr(),
                i32::from(self.width) as usize * i32::from(self.height) as usize,
            )
        }
    }
}

/// The handle to a window for software buffering.
#[derive(Debug)]
pub struct Win32Impl<D: ?Sized, W> {
    /// The window handle.
    window: OnlyUsedFromOrigin<HWND>,

    /// The device context for the window.
    dc: OnlyUsedFromOrigin<Gdi::HDC>,

    /// The buffer used to hold the image.
    buffer: Option<Buffer>,

    /// The handle for the window.
    ///
    /// This should be kept alive in order to keep `window` valid.
    handle: W,

    /// The display handle.
    ///
    /// We don't use this, but other code might.
    _display: PhantomData<D>,
}

impl<D: ?Sized, W> Drop for Win32Impl<D, W> {
    fn drop(&mut self) {
        // Release our resources.
        Allocator::get().release(self.window.0, self.dc.0);
    }
}

impl<D: HasDisplayHandle, W: HasWindowHandle> Win32Impl<D, W> {
    fn asked_for_by_windows(&self) -> bool {
        unsafe { Gdi::GetUpdateRect(self.window.0, ptr::null_mut(), 0) != 0 }
    }

    fn present_with_damage(&mut self, damage: &[Rect]) -> Result<(), SoftBufferError> {
        let buffer = self.buffer.as_mut().unwrap();
        if HELD.load(Ordering::Relaxed) {
            buffer.presented = false;
            unsafe { Gdi::ValidateRect(self.window.0, ptr::null_mut()) };
            return Ok(());
        }
        for rect in damage.iter().copied() {
            let (x, y, width, height) = (|| {
                Some((
                    i32::try_from(rect.x).ok()?,
                    i32::try_from(rect.y).ok()?,
                    i32::try_from(rect.width.get()).ok()?,
                    i32::try_from(rect.height.get()).ok()?,
                ))
            })()
            .filter(|(x, y, width, height)| {
                *x + *width <= buffer.width.get() && *y + *height <= buffer.height.get()
            })
            .ok_or(SoftBufferError::DamageOutOfRange { rect })?;
            let info = Gdi::BITMAPINFO {
                bmiHeader: Gdi::BITMAPINFOHEADER {
                    biSize: mem::size_of::<Gdi::BITMAPINFOHEADER>() as u32,
                    biWidth: buffer.width.get(),
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: Gdi::BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            unsafe {
                let first_row = buffer.pixels.as_ptr().add(y as usize * buffer.width.get() as usize);
                Gdi::SetDIBitsToDevice(
                    self.dc.0,
                    x,
                    y,
                    width as u32,
                    height as u32,
                    x,
                    0,
                    0,
                    height as u32,
                    first_row.cast(),
                    &info,
                    Gdi::DIB_RGB_COLORS,
                );
            }
        }
        unsafe { Gdi::ValidateRect(self.window.0, ptr::null_mut()) };
        buffer.presented = true;

        Ok(())
    }
}

impl<D: HasDisplayHandle, W: HasWindowHandle> SurfaceInterface<D, W> for Win32Impl<D, W> {
    type Context = D;
    type Buffer<'a>
        = BufferImpl<'a, D, W>
    where
        Self: 'a;

    /// Create a new `Win32Impl` from a `Win32WindowHandle`.
    fn new(window: W, _display: &D) -> Result<Self, crate::error::InitError<W>> {
        let raw = window.window_handle()?.as_raw();
        let RawWindowHandle::Win32(handle) = raw else {
            return Err(crate::InitError::Unsupported(window));
        };

        // Get the handle to the device context.
        // SAFETY: We have confirmed that the window handle is valid.
        let hwnd = handle.hwnd.get() as HWND;
        let dc = Allocator::get().get_dc(hwnd);

        // GetDC returns null if there is a platform error.
        if dc.is_null() {
            return Err(SoftBufferError::PlatformError(
                Some("Device Context is null".into()),
                Some(Box::new(io::Error::last_os_error())),
            )
            .into());
        }

        Ok(Self {
            dc: dc.into(),
            window: hwnd.into(),
            buffer: None,
            handle: window,
            _display: PhantomData,
        })
    }

    #[inline]
    fn window(&self) -> &W {
        &self.handle
    }

    fn resize(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<(), SoftBufferError> {
        let (width, height) = (|| {
            let width = NonZeroI32::try_from(width).ok()?;
            let height = NonZeroI32::try_from(height).ok()?;
            Some((width, height))
        })()
        .ok_or(SoftBufferError::SizeOutOfRange { width, height })?;

        if let Some(buffer) = self.buffer.as_ref() {
            if buffer.width == width && buffer.height == height {
                return Ok(());
            }
        }

        self.buffer = None;
        self.buffer = Some(Buffer::new(width, height)?);

        Ok(())
    }

    fn buffer_mut(&mut self) -> Result<BufferImpl<'_, D, W>, SoftBufferError> {
        match self.buffer.as_mut() {
            Some(buffer) => buffer.take_back()?,
            None => panic!("Must set size of surface before calling `buffer_mut()`"),
        }

        Ok(BufferImpl(self))
    }

    /// Fetch the buffer from the window.
    fn fetch(&mut self) -> Result<Vec<u32>, SoftBufferError> {
        Err(SoftBufferError::Unimplemented)
    }
}

#[derive(Debug)]
pub struct BufferImpl<'a, D, W>(&'a mut Win32Impl<D, W>);

impl<D: HasDisplayHandle, W: HasWindowHandle> BufferInterface for BufferImpl<'_, D, W> {
    fn width(&self) -> NonZeroU32 {
        self.0.buffer.as_ref().unwrap().width.try_into().unwrap()
    }

    fn height(&self) -> NonZeroU32 {
        self.0.buffer.as_ref().unwrap().height.try_into().unwrap()
    }

    #[inline]
    fn pixels(&self) -> &[u32] {
        self.0.buffer.as_ref().unwrap().pixels()
    }

    #[inline]
    fn pixels_mut(&mut self) -> &mut [u32] {
        self.0.buffer.as_mut().unwrap().pixels_mut()
    }

    fn age(&self) -> u8 {
        match self.0.buffer.as_ref() {
            Some(buffer) if buffer.presented && !self.0.asked_for_by_windows() => 1,
            _ => 0,
        }
    }

    fn present(self) -> Result<(), SoftBufferError> {
        let imp = self.0;
        let buffer = imp.buffer.as_ref().unwrap();
        imp.present_with_damage(&[Rect {
            x: 0,
            y: 0,
            // We know width/height will be non-negative
            width: buffer.width.try_into().unwrap(),
            height: buffer.height.try_into().unwrap(),
        }])
    }

    fn present_with_damage(self, damage: &[Rect]) -> Result<(), SoftBufferError> {
        let imp = self.0;
        imp.present_with_damage(damage)
    }
}

/// Allocator for device contexts.
///
/// Device contexts can only be allocated or freed on the thread that originated them.
/// So we spawn a thread specifically for allocating and freeing device contexts.
/// This is the interface to that thread.
struct Allocator {
    /// The channel for sending commands.
    sender: Mutex<mpsc::Sender<Command>>,
}

impl Allocator {
    /// Get the global instance of the allocator.
    fn get() -> &'static Allocator {
        static ALLOCATOR: OnceLock<Allocator> = OnceLock::new();
        ALLOCATOR.get_or_init(|| {
            let (sender, receiver) = mpsc::channel::<Command>();

            // Create a thread responsible for DC handling.
            thread::Builder::new()
                .name(concat!("softbuffer_", env!("CARGO_PKG_VERSION"), "_dc_allocator").into())
                .spawn(move || {
                    while let Ok(command) = receiver.recv() {
                        command.handle();
                    }
                })
                .expect("failed to spawn the DC allocator thread");

            Allocator {
                sender: Mutex::new(sender),
            }
        })
    }

    /// Send a command to the allocator thread.
    fn send_command(&self, cmd: Command) {
        self.sender.lock().unwrap().send(cmd).unwrap();
    }

    /// Get the device context for a window.
    fn get_dc(&self, window: HWND) -> Gdi::HDC {
        let (callback, waiter) = mpsc::sync_channel(1);

        // Send command to the allocator.
        self.send_command(Command::GetDc { window, callback });

        // Wait for the response back.
        waiter.recv().unwrap()
    }

    /// Release a device context.
    fn release(&self, owner: HWND, dc: Gdi::HDC) {
        self.send_command(Command::Release { dc, owner });
    }
}

/// Commands to be sent to the allocator.
enum Command {
    /// Call `GetDc` to get the device context for the provided window.
    GetDc {
        /// The window to provide a device context for.
        window: HWND,

        /// Send back the device context.
        callback: mpsc::SyncSender<Gdi::HDC>,
    },

    /// Release a window-associated device context.
    Release {
        /// The device context to release.
        dc: Gdi::HDC,

        /// The window that owns this device context.
        owner: HWND,
    },
}

unsafe impl Send for Command {}

impl Command {
    /// Handle this command.
    ///
    /// This should be called on the allocator thread.
    fn handle(self) {
        match self {
            Self::GetDc { window, callback } => {
                // Get the DC and send it back.
                let dc = unsafe { Gdi::GetDC(window) };
                callback.send(dc).ok();
            }

            Self::Release { dc, owner } => {
                // Release this DC.
                unsafe {
                    Gdi::ReleaseDC(owner, dc);
                }
            }
        }
    }
}

#[derive(Debug)]
struct OnlyUsedFromOrigin<T>(T);
unsafe impl<T> Send for OnlyUsedFromOrigin<T> {}

impl<T> From<T> for OnlyUsedFromOrigin<T> {
    fn from(t: T) -> Self {
        Self(t)
    }
}
