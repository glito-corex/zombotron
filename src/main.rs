// Pas de console sur Windows
#![windows_subsystem = "windows"]

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::Result;
use ruffle_core::{
    events::{MouseButton, PlayerEvent},
    tag_utils::SwfMovieData,
    FloatDuration, Player, PlayerBuilder, ViewportDimensions,
};
use ruffle_render_wgpu::{backend::WgpuRenderBackend, target::SwapChainTarget};
use ruffle_render::quality::StageQuality;
use url::Url;

mod keys;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton as WMouse, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

#[cfg(feature = "embed")]
static EMBEDDED_SWF: &[u8] = include_bytes!("../6673.swf");

fn lock(p: &Mutex<Player>) -> MutexGuard<'_, Player> {
    p.lock().unwrap_or_else(|e| e.into_inner())
}

struct State {
    player: Arc<Mutex<Player>>, // doit rester avant `window` (ordre de destruction)
    window: Arc<Window>,
    last_tick: Instant,
    mouse: PhysicalPosition<f64>,
}

/// Réglages lus dans `swfplayer.cfg` (à côté de l'exe), ex. :
///   backend=vulkan      (dx12 | vulkan | auto)
///   quality=medium      (low | medium | high | best)
///   gpu=high            (high | low | cpu : GPU dédié / intégré / rendu logiciel)
struct Config {
    backends: wgpu::Backends,
    quality: StageQuality,
    power: wgpu::PowerPreference,
}

fn load_config() -> Config {
    let mut cfg = Config {
        backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
        quality: StageQuality::Medium, // moins de VRAM que High (MSAA réduit)
        power: wgpu::PowerPreference::HighPerformance,
    };
    let path = std::env::current_exe().map(|p| p.with_file_name("swfplayer.cfg"));
    let Ok(text) = path.and_then(std::fs::read_to_string) else { return cfg };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match (k.trim().to_lowercase().as_str(), v.trim().to_lowercase().as_str()) {
            ("backend", "dx12") => cfg.backends = wgpu::Backends::DX12,
            ("backend", "vulkan") => cfg.backends = wgpu::Backends::VULKAN,
            ("backend", "auto") => cfg.backends = wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
            ("quality", "low") => cfg.quality = StageQuality::Low,
            ("quality", "medium") => cfg.quality = StageQuality::Medium,
            ("quality", "high") => cfg.quality = StageQuality::High,
            ("quality", "best") => cfg.quality = StageQuality::Best,
            ("gpu", "high") => cfg.power = wgpu::PowerPreference::HighPerformance,
            ("gpu", "low") => cfg.power = wgpu::PowerPreference::LowPower,
            // Expérimental : rendu logiciel (CPU + RAM) via le pilote Microsoft WARP
            ("gpu", "cpu") => {
                cfg.backends = wgpu::Backends::DX12;
                std::env::set_var("WGPU_ADAPTER_NAME", "Microsoft Basic Render Driver");
            }
            _ => {}
        }
    }
    cfg
}

struct App {
    cfg: Config,
    swf: Vec<u8>,
    state: Option<State>,
}

fn load_swf() -> Result<Vec<u8>> {
    #[cfg(feature = "embed")]
    return Ok(EMBEDDED_SWF.to_vec());

    #[cfg(not(feature = "embed"))]
    {
        let path = std::env::args().nth(1).map(Into::into).unwrap_or_else(|| {
            std::env::current_exe().unwrap().with_file_name("6673.swf")
        });
        std::fs::read(&path).with_context(|| format!("lecture de {}", path.display()))
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        // Fenêtre Win32 native (winit s'appuie directement sur l'API Win32)
        let window = Arc::new(
            el.create_window(
                Window::default_attributes()
                    .with_title("SWF Player")
                    .with_inner_size(LogicalSize::new(800.0, 600.0)),
            )
            .expect("création de la fenêtre"),
        );
        let size = window.inner_size();

        // GPU : DX12 d'abord (natif Windows), Vulkan en secours, GPU dédié prioritaire
        // SAFETY : `window` vit au moins aussi longtemps que le player (voir ordre dans State)
        let target = unsafe { wgpu::SurfaceTargetUnsafe::from_window(window.as_ref()) }
            .expect("surface wgpu");
        let renderer = unsafe {
            WgpuRenderBackend::<SwapChainTarget>::for_window_unsafe(
                target,
                (size.width.max(1), size.height.max(1)),
                self.cfg.backends,
                self.cfg.power,
                Some(Box::new(window.clone())),
            )
        }
        .expect("init wgpu");

        let movie = SwfMovieData::from_data(
            &self.swf,
            Url::parse("file:///game.swf").unwrap().to_string(),
            None,
            None,
        )
        .expect("SWF invalide");

        let player = PlayerBuilder::new()
            .with_renderer(renderer)
            .with_movie(movie)
            .with_autoplay(true)
            .with_quality(self.cfg.quality)
            // TODO audio : copier le backend cpal de ruffle/desktop/src/audio.rs
            // puis .with_audio(...) ici (sinon le jeu est muet).
            .build();

        lock(&player).set_viewport_dimensions(ViewportDimensions {
            width: size.width,
            height: size.height,
            scale_factor: window.scale_factor(),
        });

        self.swf = Vec::new(); // libère la RAM du buffer source
        self.state = Some(State {
            window,
            player,
            last_tick: Instant::now(),
            mouse: PhysicalPosition::new(0.0, 0.0),
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        let Some(s) = self.state.as_mut() else { return };
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(sz) => {
                if sz.width == 0 || sz.height == 0 {
                    return; // minimisé : rien à faire
                }
                lock(&s.player).set_viewport_dimensions(ViewportDimensions {
                    width: sz.width,
                    height: sz.height,
                    scale_factor: s.window.scale_factor(),
                });
            }
            WindowEvent::CursorMoved { position, .. } => {
                s.mouse = position;
                lock(&s.player).handle_event(PlayerEvent::MouseMove {
                    x: position.x,
                    y: position.y,
                });
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let b = match button {
                    WMouse::Left => MouseButton::Left,
                    WMouse::Right => MouseButton::Right,
                    WMouse::Middle => MouseButton::Middle,
                    _ => return,
                };
                let (x, y) = (s.mouse.x, s.mouse.y);
                let e = match state {
                    ElementState::Pressed => PlayerEvent::MouseDown { x, y, button: b, index: None },
                    ElementState::Released => PlayerEvent::MouseUp { x, y, button: b },
                };
                lock(&s.player).handle_event(e);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let key = keys::to_ruffle(&event);
                let mut p = lock(&s.player);
                match event.state {
                    ElementState::Pressed => {
                        p.handle_event(PlayerEvent::KeyDown { key });
                        if let Some(text) = &event.text {
                            for codepoint in text.chars().filter(|c| !c.is_control()) {
                                p.handle_event(PlayerEvent::TextInput { codepoint });
                            }
                        }
                    }
                    ElementState::Released => {
                        p.handle_event(PlayerEvent::KeyUp { key });
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                // Une erreur mémoire GPU ne ferme plus l'app : on saute la frame
                let _ = catch_unwind(AssertUnwindSafe(|| lock(&s.player).render()));
            }
            _ => {}
        }
    }

    // Pas de boucle active : on dort jusqu'à la prochaine frame du SWF → CPU ~0 % en idle
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(s) = self.state.as_mut() else { return };

        // Fenêtre minimisée : on dort longtemps, on ne calcule rien
        if s.window.is_minimized().unwrap_or(false) {
            s.last_tick = Instant::now();
            el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(250)));
            return;
        }

        let now = Instant::now();
        let dt = now.duration_since(s.last_tick);
        s.last_tick = now;

        let res = catch_unwind(AssertUnwindSafe(|| {
            let mut p = lock(&s.player);
            p.tick(FloatDuration::from_secs(dt.as_secs_f64()));
            let next = p.time_til_next_frame();
            if p.needs_render() {
                s.window.request_redraw();
            }
            next
        }));
        let next = res.unwrap_or(Duration::from_millis(50));
        el.set_control_flow(ControlFlow::WaitUntil(now + next));
    }
}

/// Écrit l'erreur dans swfplayer-error.log (à côté de l'exe) et l'affiche dans une boîte de dialogue
fn report(msg: &str) {
    let path = std::env::current_exe()
        .map(|p| p.with_file_name("swfplayer-error.log"))
        .unwrap_or_else(|_| "swfplayer-error.log".into());
    let _ = std::fs::write(path, msg);
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(h: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let text: Vec<u16> = msg.encode_utf16().chain(Some(0)).collect();
        let cap: Vec<u16> = "swfplayer - erreur".encode_utf16().chain(Some(0)).collect();
        unsafe { MessageBoxW(core::ptr::null_mut(), text.as_ptr(), cap.as_ptr(), 0x10) };
    }
}

fn run() -> Result<()> {
    let swf = load_swf()?;
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Wait);
    el.run_app(&mut App { cfg: load_config(), swf, state: None })?;
    Ok(())
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("Panic : {info}");
        // Erreurs GPU non fatales (mémoire / texture invalide) : journalisées, sans boîte de dialogue
        if msg.contains("Out of Memory") || msg.contains("Validation Error") || msg.contains("wgpu error") {
            use std::io::Write;
            use std::sync::atomic::{AtomicUsize, Ordering};
            static COUNT: AtomicUsize = AtomicUsize::new(0);
            if COUNT.fetch_add(1, Ordering::Relaxed) < 30 {
                let path = std::env::current_exe()
                    .map(|p| p.with_file_name("swfplayer-gpu.log"))
                    .unwrap_or_else(|_| "swfplayer-gpu.log".into());
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    let _ = writeln!(f, "{msg}\n---");
                }
            }
        } else {
            report(&msg);
        }
    }));
    if let Err(e) = run() {
        report(&format!("Erreur : {e:?}"));
    }
}
