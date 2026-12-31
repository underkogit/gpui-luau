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

use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::Duration;

use eframe::{
    egui::{CentralPanel, Context, Pos2, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId},
    run_native, App, CreationContext, Frame, NativeOptions,
};

use crate::runtime::Runtime;

/// Готовое приложение: исполняет .luau-скрипт и рендерит его дерево виджетов.
pub struct LuauApp {
    pub runtime: Runtime,
    /// `ViewportCommand::Visible(true)` уже отправлен.
    shown: bool,
    /// Попытки принудительного показа окна (см. шапку модуля).
    show_attempts: u32,
    /// Hot reload (Debug): флаг «скрипт-файл сохранён» + новый исходник.
    /// Пишет наблюдатель-поток, читает рендер-поток в `App::ui`.
    hot_changed: Arc<AtomicBool>,
    hot_pending: Arc<Mutex<Option<String>>>,
    /// Hot reload включён: тогда `logic` просит перерисовку каждый кадр —
    /// иначе winit-цикл eframe засыпает без внешних событий (окно не в
    /// фокусе) и сохранённый файл остаётся незамеченным.
    hot_active: bool,
}

impl LuauApp {
    pub fn new(
        runtime: Runtime,
        hot_changed: Arc<AtomicBool>,
        hot_pending: Arc<Mutex<Option<String>>>,
        hot_active: bool,
    ) -> Self {
        Self {
            runtime,
            shown: false,
            show_attempts: 0,
            hot_changed,
            hot_pending,
            hot_active,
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
        // Hot reload: самодрав-реперент каждый кадр (см. поле hot_active).
        if self.hot_active {
            ctx.request_repaint();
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

        // Hot reload (Debug): файл скрипта сохранён — переисполняем его в
        // свежем рантайме и рендерим новое дерево в этом же кадре.
        if self.hot_changed.swap(false, Ordering::Relaxed) {
            eprintln!("[luau_ui] hot reload: флаг замечен в кадре, делаю reload");
            // Guard мьютекса дропается на конце let — внутри блока можно
            // брать &mut self (reload).
            let pending_src = self
                .hot_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(src) = pending_src {
                self.reload(ui, src);
            }
        }

        // CentralPanel без отступов — координаты виджетов = экранные.
        CentralPanel::default().show(ui, |ui| {
            self.runtime.render(ui);
        });
    }
}

impl LuauApp {
    /// Hot reload: новый рантайм из свежего исходника; старые secondary-окна
    /// закрываются. При ошибке (runtime/скрипт) текущий рантайм сохраняется,
    /// ошибка печатается в stderr — окно продолжает работать на старом дереве.
    fn reload(&mut self, ui: &mut Ui, src: String) {
        // Закрыть вьюпорты secondary-окон старого рантайма.
        let uids: Vec<u64> = {
            let g = self
                .runtime
                .registry
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            g.specs
                .iter()
                .filter(|s| s.launched && !s.is_main)
                .map(|s| s.uid)
                .collect()
        };
        if !uids.is_empty() {
            let ctx = ui.ctx();
            for uid in uids {
                ctx.send_viewport_cmd_to(ViewportId::from_hash_of(uid), ViewportCommand::Close);
            }
        }
        let fresh = match Runtime::new() {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("[luau_ui] hot reload: ошибка рантайма: {e}");
                return;
            }
        };
        if let Err(e) = fresh.eval(&src) {
            eprintln!("[luau_ui] hot reload: ошибка скрипта: {e}");
            return;
        }
        // Главный WinFrame нового рантайма = уже запущенное OS-окно.
        let main_uid = {
            let g = fresh.registry.lock().unwrap_or_else(|e| e.into_inner());
            g.main().map(|s| s.uid)
        };
        if let Some(uid) = main_uid {
            fresh
                .registry
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_mut(uid)
                .map(|s| s.launched = true);
        }
        self.runtime = fresh;
        println!("[luau_ui] hot reload: скрипт переисполнен");
    }
}

/// Наблюдатель за файлом скрипта (Debug): каждые 300 мс сверяет mtime; при
/// изменении кладёт свежий исходник в `pending` и поднимает флаг `changed`.
/// Перечитывает через 150 мс после детекта — чтобы поймать конец записи файла.
fn spawn_hot_reload(
    watch: std::path::PathBuf,
    changed: Arc<AtomicBool>,
    pending: Arc<Mutex<Option<String>>>,
) {
    thread::spawn(move || {
        let mut last = std::fs::metadata(&watch).and_then(|m| m.modified()).ok();
        loop {
            thread::sleep(Duration::from_millis(300));
            let Ok(modified) = std::fs::metadata(&watch).and_then(|m| m.modified()) else {
                continue;
            };
            if last != Some(modified) {
                last = Some(modified);
                thread::sleep(Duration::from_millis(150)); // settle после записи
                if let Ok(src) = std::fs::read_to_string(&watch) {
                    *pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(src);
                    changed.store(true, Ordering::Relaxed);
                }
            }
        }
    });
}

/// Создать рантайм, исполнить .luau-скрипт и запустить окно (блокирующий вызов).
///
/// `watch` — путь к .luau-файлу для hot reload (Debug): при сохранении файла
/// скрипт переисполняется в свежем рантайме без перезапуска окна. `None` —
/// слежения нет (Release-поведение).
///
/// Ошибки скрипта/окна возвращаются вызывающему (демо не глотает их).
///
/// Геометрия главного окна берётся из реестра: первый созданный `WinFrame`
/// (задача 07) задаёт заголовок/размер/позицию (centered → центр монитора).
pub fn run(script: &str, watch: Option<&Path>) -> Result<(), String> {
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    runtime.eval(script).map_err(|e| e.to_string())?;

    let hot_changed = Arc::new(AtomicBool::new(false));
    let hot_pending = Arc::new(Mutex::new(None));
    if let Some(path) = watch {
        spawn_hot_reload(path.to_path_buf(), hot_changed.clone(), hot_pending.clone());
    }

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
        Box::new(move |_cc: &CreationContext| {
            Ok(Box::new(LuauApp::new(
                runtime,
                hot_changed,
                hot_pending,
                watch.is_some(),
            )))
        }),
    )
    .map_err(|e| e.to_string())
}
