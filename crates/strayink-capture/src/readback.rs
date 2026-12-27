//! One staging texture per recording. Only the requested pixels cross from GPU to CPU.

use windows::Graphics::Capture::Direct3D11CaptureFrame;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, *};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows_core::{Interface, Result};

/// xcap identifies a monitor by its HMONITOR's low 32 bits. Use the adapter driving
/// that monitor so a second GPU needn't copy the desktop to the default adapter.
pub fn device(display: u32) -> Result<(HMONITOR, ID3D11Device, IDirect3DDevice)> {
    // SAFETY: DXGI returns owned interfaces and D3D11 writes into an empty output slot.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for index in 0.. {
            let adapter = factory.EnumAdapters1(index)?;
            for output in 0.. {
                let Ok(output) = adapter.EnumOutputs(output) else { break };
                let monitor = output.GetDesc()?.Monitor;
                if monitor.0 as u32 != display { continue }
                let mut device = None;
                D3D11CreateDevice(
                    &adapter, D3D_DRIVER_TYPE_UNKNOWN, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None, D3D11_SDK_VERSION, Some(&mut device), None, None,
                )?;
                let device = device.ok_or(E_FAIL)?;
                let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
                let direct = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?;
                return Ok((monitor, device, direct.cast()?));
            }
        }
        Err(E_FAIL.into())
    }
}

pub struct Readback {
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    region: D3D11_BOX,
    size: SizeInt32,
}

impl Readback {
    pub fn new(device: &ID3D11Device, size: SizeInt32, crop: Option<[u32; 4]>) -> Result<Self> {
        if size.Width <= 0 || size.Height <= 0 { return Err(E_INVALIDARG.into()) }
        let [x, y, width, height] = crop.unwrap_or([0, 0, size.Width as u32, size.Height as u32]);
        if width == 0 || height == 0 || x.saturating_add(width) > size.Width as u32
            || y.saturating_add(height) > size.Height as u32 {
            return Err(E_INVALIDARG.into());
        }
        let region = D3D11_BOX { left: x, top: y, right: x + width, bottom: y + height, front: 0, back: 1 };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width, Height: height, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut staging = None;
        // SAFETY: Both resources belong to this session's device. No initial pixels are read.
        let context = unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut staging))?;
            device.GetImmediateContext()?
        };
        Ok(Self { context, staging: staging.ok_or(E_FAIL)?, region, size })
    }

    pub fn copy(&mut self, frame: &Direct3D11CaptureFrame, take: impl FnOnce(usize) -> Vec<u8>) -> Result<super::Frame> {
        if frame.ContentSize()? != self.size { return Err(E_INVALIDARG.into()) }
        let access = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?;
        let width = (self.region.right - self.region.left) as usize;
        let height = (self.region.bottom - self.region.top) as usize;
        let stride = width * 4;
        let mut pixels = take(stride * height);
        pixels.clear();
        pixels.reserve(stride * height);
        // SAFETY: The BGRA frame pool has a fixed texture size. The crop was validated
        // against it at creation. Map blocks until the copy completes. Only the pixel
        // bytes of each row are initialized, and no reference escapes Unmap.
        unsafe {
            let texture: ID3D11Texture2D = access.GetInterface()?;
            self.context.CopySubresourceRegion(&self.staging, 0, 0, 0, 0, &texture, 0, Some(&self.region));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let pitch = mapped.RowPitch as usize;
            let data = mapped.pData.cast::<u8>();
            if pitch == stride {
                pixels.extend_from_slice(std::slice::from_raw_parts(data, stride * height));
            } else {
                for row in 0..height {
                    pixels.extend_from_slice(std::slice::from_raw_parts(data.add(row * pitch), stride));
                }
            }
            self.context.Unmap(&self.staging, 0);
        }
        Ok(super::Frame { width, height, pixels })
    }
}
