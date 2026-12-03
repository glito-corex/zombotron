// Pas de console sur Windows
#![windows_subsystem = "windows"]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use ruffle_core::{
    events::{MouseButton, PlayerEvent},
    tag_utils::SwfMovieData,
    FloatDuration, Player, PlayerBuilder, ViewportDimensions,
};
use ruffle_render_wgpu::{backend::WgpuRenderBackend, target::SwapChainTarget};
use url::Url;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton as WMouse, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

#[cfg(feature = "embed")]
static EMBEDDED_SWF: &[u8] = include_bytes!("../6673.swf");

struct State {
    player: Arc<Mutex<Player>>, // doit rester avant `window` (ordre de destruction)
    window: Arc<Window>,
    last_tick: Instant,
    mouse: PhysicalPosition<f64>,
}

struct App {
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
                wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
                wgpu::PowerPreference::HighPerformance,
                None,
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
            // TODO audio : copier le backend cpal de ruffle/desktop/src/audio.rs
            // puis .with_audio(...) ici (sinon le jeu est muet).
            .build();

        player.lock().unwrap().set_viewport_dimensions(ViewportDimensions {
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
                s.player.lock().unwrap().set_viewport_dimensions(ViewportDimensions {
                    width: sz.width,
                    height: sz.height,
                    scale_factor: s.window.scale_factor(),
                });
            }
            WindowEvent::CursorMoved { position, .. } => {
                s.mouse = position;
                s.player.lock().unwrap().handle_event(PlayerEvent::MouseMove {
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
                s.player.lock().unwrap().handle_event(e);
            }
            // TODO clavier : reprendre winit_to_ruffle_key_descriptor
            // depuis ruffle/desktop/src/util.rs
            WindowEvent::RedrawRequested => {
                s.player.lock().unwrap().render();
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

        let mut p = s.player.lock().unwrap();
        p.tick(FloatDuration::from_secs(dt.as_secs_f64()));
        let next = p.time_til_next_frame();
        if p.needs_render() {
            s.window.request_redraw();
        }
        drop(p);
        el.set_control_flow(ControlFlow::WaitUntil(now + next));
    }
}

fn main() -> Result<()> {
    let swf = load_swf()?;
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Wait);
    el.run_app(&mut App { swf, state: None })?;
    Ok(())
}
