//! Готовое eframe-приложение поверх [`Runtime`](crate::runtime::Runtime).
//!
//! Здесь инкапсулированы все обходные пути eframe/winit, чтобы демо-проектам
//! не приходилось писать костыли (задача пользователя):
//!
//! 1. **Скрытое окно.** eframe 0.38 создаёт окно скрытым (`.with_visible(false)`,
//!    фикс white-flash, emilk/egui#3631) и показывает его только после первого
//!    *отрисованного* кадра (`post_rendering` → `set_visible(true)`). Но winit
//!    выставляет внутренний флаг `VISIBLE` ещё в `WM_CREATE`, где `ShowWindow`
//!    на части машин (NVIDIA-драйверы и др.) окно фактически не показывает;
//!    повторный `set_visible(true)` даёт пустой diff состояний → `ShowWindow`
//!    не вызывается → окно висит скрытым («белое», «Не отвечает» в заголовке).
//!    Обход: форсируем переход `hide → show` через `winit_window()` (гарантирует
//!    `ShowWindow` в нормальном контексте) + `ViewportCommand::Visible(true)`.
//!
//! 2. **Дедлок очереди `draw.*`.** Лок очереди берётся только на короткие
//!    take/push и никогда не удерживается через вызовы Lua-колбэков
//!    (см. `engine/mod.rs` и `Runtime::render`).

use eframe::{
    egui::{CentralPanel, Context, Pos2, Ui, ViewportBuilder, ViewportCommand, Vec2},
    App, CreationContext, Frame, NativeOptions, run_native,
};

use crate::runtime::Runtime;

/// Готовое приложение: исполняет .luau-скрипт и рендерит его дерево виджетов.
pub struct LuauApp {
    pub runtime: Runtime,
    /// `ViewportCommand::Visible(true)` уже отправлен.
    shown: bool,
    /// Попытки принудительного показа окна (см. шапку модуля).
    show_attempts: u32,
}

impl LuauApp {
    pub fn new(runtime: Runtime) -> Self {
        Self {
            runtime,
            shown: false,
            show_attempts: 0,
        }
    }
}

impl App for LuauApp {
    /// Логика тикает каждый проход, в т.ч. когда окно скрыто — поэтому команда
    /// `Visible(true)` гарантированно доходит до вьюпорта.
    fn logic(&mut self, ctx: &Context, _frame: &mut Frame) {
        if !self.shown {
            self.shown = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        // Обход скрытого окна eframe/winit (подробности в шапке модуля):
        // форсируем переход состояния hide→show — он гарантирует ShowWindow
        // вне WM_CREATE. 3 попытки — на случай гонки инициализации окна.
        if self.show_attempts < 3 {
            self.show_attempts += 1;
            if let Some(w) = frame.winit_window() {
                w.set_visible(false);
                w.set_visible(true);
            }
        }

        // Реальные границы главного окна -> реестр (GetSize/GetPos WinFrame).
        if let Some(w) = frame.winit_window() {
            let main_uid = self
                .runtime
                .registry
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .main()
                .map(|s| s.uid);
            if let Some(uid) = main_uid {
                let pp = ui.ctx().pixels_per_point().max(0.01);
                let pos = w.outer_position().unwrap_or_default();
                let size = w.outer_size();
                self.runtime
                    .registry
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .bounds
                    .insert(
                        uid,
                        (
                            pos.x as f32 / pp,
                            pos.y as f32 / pp,
                            size.width as f32 / pp,
                            size.height as f32 / pp,
                        ),
                    );
            }
        }

        // CentralPanel без отступов — координаты виджетов = экранные.
        CentralPanel::default().show(ui, |ui| {
            self.runtime.render(ui);
        });
    }
}

/// Создать рантайм, исполнить .luau-скрипт и запустить окно (блокирующий вызов).
///
/// Ошибки скрипта/окна возвращаются вызывающему (демо не глотает их).
///
/// Геометрия главного окна берётся из реестра: первый созданный `WinFrame`
/// (задача 07) задаёт заголовок/размер/позицию (centered → центр монитора).
pub fn run(script: &str) -> Result<(), String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    runtime.eval(script).map_err(|e| e.to_string())?;

    let mut native_options = NativeOptions::default();
    let main = runtime
        .registry
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .main()
        .cloned();
    if let Some(main) = main {
        runtime
            .registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(main.uid)
            .map(|s| s.launched = true);
        let mut vp = ViewportBuilder::default();
        vp.title = Some(main.title);
        vp.inner_size = Some(Vec2::new(main.w, main.h));
        if main.centered {
            if let Some(m) = runtime.monitors.get(main.monitor) {
                let (cx, cy) = m.center();
                vp.position = Some(Pos2::new(cx - main.w / 2.0, cy - main.h / 2.0));
            }
        }
        native_options.viewport = vp;
    }

    run_native(
        "luau_ui",
        native_options,
        Box::new(move |_cc: &CreationContext| Ok(Box::new(LuauApp::new(runtime)))),
    )
    .map_err(|e| e.to_string())
}