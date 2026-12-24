//! Type-check only: one source file that has to compile for both iOS (Metal) and the web.
//! `cargo check --target aarch64-apple-ios` works on Linux; linking and running need a Mac.
uniffi::setup_scaffolding!();

#[derive(uniffi::Record)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[uniffi::export]
pub fn midpoint(a: Point, b: Point) -> Point {
    Point { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }
}

/// Shared by every platform: only surface creation differs.
pub fn clear(device: &wgpu::Device, queue: &wgpu::Queue, view: &wgpu::TextureView) {
    let mut enc = device.create_command_encoder(&Default::default());
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    queue.submit([enc.finish()]);
}

/// `layer` must point to a live `CAMetalLayer` that SwiftUI/UIKit owns.
#[cfg(target_os = "ios")]
pub unsafe fn surface(i: &wgpu::Instance, layer: *mut std::ffi::c_void) -> wgpu::Surface<'static> {
    unsafe { i.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer)) }.unwrap()
}
