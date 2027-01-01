//! The second window. Another thread draws it, so that the first one is never late because of it.

use crate::PlayerError;
use crate::stage::{Aside, Painter};
use crate::window::{window_error, window_size};
use fernim_render::{RenderError, Screen};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread::Scope;
use std::time::{Duration, Instant};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowId};

/// How often it is drawn even if nothing changes, for its clock.
const SECOND: Duration = Duration::from_secs(1);
/// The size that it has if the screen is large enough.
const SIZE: (u32, u32) = (1280, 720);

/// What the thread that draws is told.
enum Told<Page> {
    Open(Box<Screen>, Arc<Window>, Page),
    Page(Page),
    Size(u32, u32),
    /// It has to be drawn again.
    Redraw,
    /// Nothing can be drawn from now on. It answers when it has let the window go.
    Close(Sender<()>),
}

/// The second window, open or not.
pub(crate) struct Side<Page> {
    title: String,
    options: fernim_render::RenderOptions,
    /// To the thread that draws, which ends when this is dropped.
    told: Sender<Told<Page>>,
    window: Option<Arc<Window>>,
    /// Those that are closed but may still be being drawn to, until it is told that they are not.
    /// One that is covered can take a second.
    leaving: Vec<(Arc<Window>, Receiver<()>)>,
    /// The last page that was told.
    page: Option<Page>,
}

impl<Page: Clone + PartialEq + Send> Side<Page> {
    /// Not open yet.
    pub(crate) fn new<'scope, 'env>(
        aside: Aside<'env, Page>,
        scope: &'scope Scope<'scope, 'env>,
    ) -> Self
    where
        Page: 'env,
    {
        let (told, orders) = channel();
        let Aside { title, painter } = aside;
        let options = painter.options();
        scope.spawn(move || draw(painter, &orders));
        Self {
            title,
            options,
            told,
            window: None,
            leaving: Vec::new(),
            page: None,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.window.is_some()
    }

    /// Whether it is the window `id`.
    pub(crate) fn is(&self, id: WindowId) -> bool {
        self.window.as_ref().is_some_and(|w| w.id() == id)
    }

    fn tell(&self, what: Told<Page>) {
        // the thread only ends before if it has panicked, and then that is known
        let _ = self.told.send(what);
    }

    /// Opens it, with `page` in it, in a screen with that scale. If there is one `taken`, in the
    /// middle of another where the system lets a window choose.
    pub(crate) fn open(
        &mut self,
        event_loop: &ActiveEventLoop,
        scale: f64,
        taken: Option<MonitorHandle>,
        page: Page,
    ) -> Result<(), PlayerError> {
        let screens = event_loop.available_monitors().map(|m| m.size());
        let smallest = screens.min_by_key(|size| size.width);
        let (width, height) = window_size(SIZE, smallest.map_or((1920, 1080), Into::into));
        let size: LogicalSize<f64> = PhysicalSize::new(width, height).to_logical(scale);
        let mut attributes = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(size);
        let free = taken.and_then(|taken| event_loop.available_monitors().find(|m| *m != taken));
        if let Some(screen) = free {
            let (corner, all) = (screen.position(), screen.size());
            let middle = |from: i32, all: u32, own: u32| from + all.saturating_sub(own) as i32 / 2;
            attributes = attributes.with_position(PhysicalPosition::new(
                middle(corner.x, all.width, width),
                middle(corner.y, all.height, height),
            ));
        }
        let window = event_loop.create_window(attributes).map_err(window_error)?;
        let window = Arc::new(window);
        let size = window.inner_size().into();
        let screen =
            Screen::new(Arc::clone(&window), size, self.options).map_err(PlayerError::Render)?;
        self.tell(Told::Open(
            Box::new(screen),
            Arc::clone(&window),
            page.clone(),
        ));
        self.window = Some(window);
        self.page = Some(page);
        Ok(())
    }

    /// Closes it, without waiting for what is being drawn.
    pub(crate) fn close(&mut self) {
        let Some(window) = self.window.take() else {
            return;
        };
        window.set_visible(false);
        let (gone, is_gone) = channel();
        self.tell(Told::Close(gone));
        // the window is the last to go, and goes in this thread, as some systems want
        self.leaving.push((window, is_gone));
    }

    /// Lets go the windows that are closed and nothing draws to.
    pub(crate) fn sweep(&mut self) {
        self.leaving
            .retain(|(_, is_gone)| is_gone.try_recv() == Err(TryRecvError::Empty));
    }

    /// Closes it, and waits until nothing is left of it.
    pub(crate) fn end(&mut self) {
        self.close();
        for (window, is_gone) in self.leaving.drain(..) {
            let _ = is_gone.recv();
            drop(window);
        }
    }

    /// Makes it show `page`, if it is open and did not.
    pub(crate) fn show(&mut self, page: Page) {
        if self.is_open() && self.page.as_ref() != Some(&page) {
            self.page = Some(page.clone());
            self.tell(Told::Page(page));
        }
    }

    pub(crate) fn window_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.close(),
            WindowEvent::Resized(size) => self.tell(Told::Size(size.width, size.height)),
            WindowEvent::RedrawRequested | WindowEvent::ScaleFactorChanged { .. } => {
                self.tell(Told::Redraw);
            }
            _ => {}
        }
    }
}

/// What is drawn.
struct Open<Page> {
    screen: Box<Screen>,
    window: Arc<Window>,
    page: Page,
}

/// Draws until nobody can tell it anything.
fn draw<Page>(mut painter: Box<dyn Painter<Page> + '_>, orders: &Receiver<Told<Page>>) {
    let mut open: Option<Open<Page>> = None;
    let mut next = Instant::now();
    loop {
        // without a window there is nothing to do until it is told
        let wait = if open.is_some() {
            next.saturating_duration_since(Instant::now())
        } else {
            Duration::MAX
        };
        let mut told = match orders.recv_timeout(wait) {
            Ok(told) => Some(told),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // all that has come, to draw it once
        while let Some(what) = told {
            match what {
                Told::Open(screen, window, page) => {
                    open = Some(Open {
                        screen,
                        window,
                        page,
                    });
                }
                Told::Page(page) => {
                    if let Some(open) = &mut open {
                        open.page = page;
                    }
                }
                Told::Size(width, height) => {
                    if let Some(open) = &mut open
                        && let Err(e) = open.screen.resize(width, height)
                    {
                        eprintln!("error: the second window: {e}");
                    }
                }
                Told::Redraw => {}
                Told::Close(gone) => {
                    open = None;
                    let _ = gone.send(());
                }
            }
            told = orders.try_recv().ok();
        }
        next = Instant::now() + SECOND;
        if let Some(Open {
            screen,
            window,
            page,
        }) = &mut open
        {
            let frame = painter.paint(page, screen.gpu());
            match screen.show(&frame, &[], || window.pre_present_notify()) {
                // one that is refused or lost is tried again in a second
                Ok(_) | Err(RenderError::Surface(_)) => {}
                Err(e) => {
                    eprintln!("error: the second window cannot go on: {e}");
                    open = None;
                }
            }
        }
    }
}
