//! Per-display session filtering. These two interfaces are in the Windows SDK
//! 10.0.26100.9457 metadata but not yet in windows-rs 0.101.

use std::ffi::c_void;
use std::sync::OnceLock;
use windows::Foundation::Metadata::ApiInformation;
use windows::Graphics::Capture::{Direct3D11CaptureFrame, GraphicsCaptureSession};
use windows::UI::WindowId;
use windows::Win32::Foundation::{E_NOINTERFACE, HWND};
use windows_collections::IIterable;
use windows_core::{HRESULT, IInspectable_Vtbl, Interface, Result, h};

// Keep the ABI order from Windows.Foundation.UniversalApiContract.winmd (Set before Get).
windows_core::imp::define_winrt_interface!(
    IDisplayGraphicsCaptureSession, DisplayVtable, 0xbb91f61b_218a_587d_8580_2701a74c0525
);
#[repr(C)]
pub struct DisplayVtable {
    base: IInspectable_Vtbl,
    set: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u64) -> HRESULT,
    get: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

windows_core::imp::define_winrt_interface!(
    IDirect3D11CaptureFrame3, FrameVtable, 0x71616dc8_fea5_5741_a3d8_591acc39a9ee
);
#[repr(C)]
pub struct FrameVtable {
    base: IInspectable_Vtbl,
    iteration: unsafe extern "system" fn(*mut c_void, *mut u64) -> HRESULT,
}

static SUPPORTED: OnceLock<bool> = OnceLock::new();

pub fn check_support() -> Result<()> {
    // Older builds don't have frame iterations. Skip the device and frame pool entirely.
    // SetWindowExclusionList itself lives on an optional interface, not the session class.
    if SUPPORTED.get().is_none() && matches!(ApiInformation::IsPropertyPresent(
        h!("Windows.Graphics.Capture.Direct3D11CaptureFrame"), h!("ConfigurationIteration"),
    ), Ok(false)) {
        let _ = SUPPORTED.set(false);
    }
    if SUPPORTED.get() == Some(&false) { return Err(E_NOINTERFACE.into()) }
    Ok(())
}

pub fn display(session: &GraphicsCaptureSession) -> Result<IDisplayGraphicsCaptureSession> {
    // Query the live session. Even Windows builds with the right number may lack this update.
    let display = session.cast::<IDisplayGraphicsCaptureSession>();
    match &display {
        Ok(_) => { let _ = SUPPORTED.set(true); }
        Err(e) if e.code() == E_NOINTERFACE => { let _ = SUPPORTED.set(false); }
        _ => {}
    }
    display
}

pub fn exclude(display: &IDisplayGraphicsCaptureSession, ink: HWND) -> Result<u64> {
    let windows = IIterable::<WindowId>::from(vec![WindowId { Value: ink.0 as u64 }]);
    let mut iteration = 0;
    // SAFETY: QueryInterface supplied this vtable. The iterable and output live through the call.
    unsafe { (display.vtable().set)(display.as_raw(), windows.as_raw(), &mut iteration).ok()? };
    Ok(iteration)
}

pub fn iteration(frame: &Direct3D11CaptureFrame) -> Result<u64> {
    let frame = frame.cast::<IDirect3D11CaptureFrame3>()?;
    let mut value = 0;
    // SAFETY: The queried frame owns the interface and the output is a writable UInt64.
    unsafe { (frame.vtable().iteration)(frame.as_raw(), &mut value).ok()? };
    Ok(value)
}
