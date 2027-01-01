use crate::error::RenderError;
use raw_window_handle::{HandleError, HasDisplayHandle, HasWindowHandle};
use std::sync::{Arc, OnceLock};

/// A GPU device and its queue, shared by every [`Renderer`](crate::Renderer).
///
/// Creating one is slow (it opens the driver), so make it once and pass it
/// by reference. It is `Sync`: renderers on several threads can share it.
///
/// Avoid several contexts on parallel threads in debug builds. There wgpu
/// names every Vulkan object, and the Vulkan loader (seen with 1.4.341) can
/// segfault when one thread drops its context while another is creating
/// objects. One context per process, even dropped at the end, is not
/// affected, and neither are release builds.
///
/// ```no_run
/// use fernim_render::GpuContext;
///
/// let gpu = GpuContext::new()?;
/// # Ok::<(), fernim_render::RenderError>(())
/// ```
pub struct GpuContext {
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    /// The last field, to be dropped after the GPU.
    pub(crate) window: Option<KeptWindow>,
}

/// The window that a GPU was opened for. Whatever has something of that GPU and may outlive
/// its context keeps one too, and drops it last: a window may own the connection to the
/// display, and on Wayland EGL crashes if it terminates with that closed.
pub(crate) type KeptWindow = Arc<dyn Send + Sync>;

impl GpuContext {
    /// Opens the high-performance adapter of any backend with default limits.
    ///
    /// Returns [`RenderError::NoAdapter`] when the machine has no usable GPU
    /// and [`RenderError::RequestDevice`] when the driver refuses a device.
    pub fn new() -> Result<GpuContext, RenderError> {
        pollster::block_on(Self::open(&instance(), None))
    }

    /// The same, with an adapter that can draw on `window`, and the surface to do it. Both
    /// keep the window.
    pub(crate) fn for_window(
        window: impl HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    ) -> Result<(GpuContext, wgpu::Surface<'static>), RenderError> {
        let window = Arc::new(window);
        // a window that is gone fails here, before the drivers are opened
        let gone = |e: HandleError| RenderError::Surface(e.to_string());
        window.window_handle().map_err(gone)?;
        window.display_handle().map_err(gone)?;
        let instance = instance();
        let surface = instance.create_surface(Arc::clone(&window)).map_err(|e| {
            // without a GPU this is what fails first, with an error that does not say it
            let any = instance.request_adapter(&wgpu::RequestAdapterOptions::default());
            match pollster::block_on(any) {
                Ok(_) => RenderError::Surface(e.to_string()),
                Err(_) => RenderError::NoAdapter,
            }
        })?;
        let mut gpu = pollster::block_on(Self::open(&instance, Some(&surface)))?;
        gpu.window = Some(window);
        Ok((gpu, surface))
    }

    async fn open(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<GpuContext, RenderError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await
            .map_err(|_| RenderError::NoAdapter)?;
        // without this feature wgpu only allows 1 and 4 samples per pixel
        let features =
            adapter.features() & wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("fernim"),
                required_features: features,
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::default(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|e| RenderError::RequestDevice(e.to_string()))?;
        Ok(GpuContext {
            adapter,
            device,
            queue,
            window: None,
        })
    }

    /// Name and backend of the adapter, e.g. `"AMD Radeon RX 6600 (Vulkan)"`.
    pub fn adapter_name(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }
}

/// Every backend there is.
fn instance() -> wgpu::Instance {
    wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..Default::default()
    })
}

/// Why `device` was lost, once it is. wgpu does not report it to [`caught`].
pub(crate) fn watch_loss(device: &wgpu::Device) -> Arc<OnceLock<String>> {
    let loss = Arc::new(OnceLock::new());
    let kept = loss.clone();
    device.set_device_lost_callback(move |reason, message| {
        let why = if message.is_empty() {
            format!("{reason:?}")
        } else {
            message
        };
        // only the first one counts
        let _ = kept.set(why);
    });
    loss
}

/// Does `work`, and returns the first error of the GPU in it instead of the panic that is
/// the default. Only what this thread does counts.
pub(crate) fn caught<T>(device: &wgpu::Device, work: impl FnOnce() -> T) -> Result<T, String> {
    use wgpu::ErrorFilter::{Internal, OutOfMemory, Validation};
    let scopes = [Validation, Internal, OutOfMemory].map(|kind| device.push_error_scope(kind));
    let done = work();
    // the last one goes first; without memory the rest fails too, so that is the cause
    let errors = scopes.into_iter().rev().map(|scope| scope.pop());
    let errors: Vec<_> = errors.filter_map(pollster::block_on).collect();
    match errors.first() {
        Some(e) => Err(e.to_string()),
        None => Ok(done),
    }
}
