//! Абстракция рендер-бэкенда (см. `Temp/06_file_structure.md` → `engine/`).
//!
//! Trait [`Engine`] позволяет менять движок (egui ↔ gpui) без переписывания
//! библиотеки: `Runtime` хранит модель (Lua-дерево виджетов) и очередь команд
//! отрисовки, а бэкенд каждый кадр обходит дерево и рисует.

pub mod app;
pub mod egui;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mlua::Lua;

use crate::runtime::WindowRegistry;

/// Команда отрисовки из Lua (`draw.RoundedBox` / `draw.Line` и т.п.).
///
/// Координаты — **локальные** относительно виджета, чей `Paint` вызывается:
/// бэкенд рисует их через `painter_at(rect_виджета)`.
#[derive(Debug, Clone)]
pub enum DrawCmd {
    /// Прямоугольник/скруглённый прямоугольник (GMod `draw.RoundedBox`).
    Rect {
        radius: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: crate::Color,
    },
    /// Отрезок (GMod `draw.Line`).
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: crate::Color,
        width: f32,
    },
    /// Текст (для pre-compute буфера окна: заголовки/подписи кнопок и лейблов).
    Text {
        x: f32,
        y: f32,
        text: String,
        color: crate::Color,
        /// true — центрировать по (x, y); false — левый край по (x, y).
        center: bool,
    },
}

/// Кадр одного окна: pre-computed команды отрисовки + hit-зоны интерактивных
/// виджетов. Вычисляется в Haupt-проходе (с Lua-колбэками), а closure egui-вьюпорта
/// только «проигрывает» буфер и складывает клики в `events` (вьюпорт-колбэк обязан
/// быть `Send + Sync + 'static`, а `mlua::Lua` — нет; см. шапку задачи 07).
#[derive(Debug, Clone, Default)]
pub struct WindowBuf {
    pub cmds: Vec<DrawCmd>,
    /// Hit-зоны интерактивных виджетов (rect в координатах окна + uid виджета).
    pub hits: Vec<(eframe::egui::Rect, u64)>,
}

/// Контекст одного кадра отрисовки.
///
/// ВАЖНО про блокировки: `queue`/`screen_size` — это `Mutex`, и лок нужно брать
/// только на короткие операции (take/push/запись), **никогда не удерживая лок
/// через вызовы Lua-колбэков**. Иначе `draw.*` изнутри `Paint(self,w,h)` попытается
/// взять тот же мьютекс на том же потоке → дедлок (std::sync::Mutex не реентерабелен).
pub struct EngineCtx<'a> {
    pub lua: &'a Lua,
    pub ui: &'a mut eframe::egui::Ui,
    pub queue: &'a std::sync::Mutex<Vec<DrawCmd>>,
    /// Размер окна (обновляется рендером; читается глобальной `ScreenSize()`).
    pub screen_size: &'a std::sync::Mutex<(f32, f32)>,
    /// Реестр окон (WinFrame): спеки + реальные границы (задача 07).
    pub registry: &'a Arc<Mutex<WindowRegistry>>,
    /// Очередь событий из вьюпортов secondary-окон: (uid виджета, имя события).
    pub events: &'a Arc<Mutex<Vec<(u64, String)>>>,
    /// Pre-computed кадры secondary-окон (uid окна -> буфер).
    pub buffers: &'a Arc<Mutex<HashMap<u64, WindowBuf>>>,
    /// Прямоугольники мониторов (physical px), для ScreenCenter(n)/Center(n).
    pub monitors: &'a [crate::runtime::MonitorRect],
}

/// Рендер-бэкенд: обходит дерево виджетов и рисует его.
pub trait Engine {
    fn render(&mut self, ctx: &mut EngineCtx);
}
