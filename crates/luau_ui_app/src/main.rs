//! Демо-приложение `luau_ui`: исполняет .luau-скрипт (модель UI на Luau) и
//! рендерит его дерево виджетов через движок (egui/eframe).
//!
//! Весь eframe-обвязку (включая обходные пути скрытого окна eframe/winit)
//! инкапсулирует библиотека: `luau_ui::run` / `luau_ui::LuauApp`.
//!
//! Запуск:
//!   * `cargo run -p luau_ui_app`              — встроенный демо-скрипт;
//!   * `cargo run -p luau_ui_app -- путь.luau` — свой .luau-скрипт.
//!
//! **Hot reload (только Debug):** скрипт читается из файла и отслеживается —
//! при сохранении файла он переисполняется в свежем рантайме без перезапуска
//! окна (наблюдатель-поток + флаг, читаемый рендер-потоком в `App::ui`).
//! В Release-сборке слежения нет: встроенный скрипт / аргумент, как раньше.

use std::path::PathBuf;

fn main() {
    // Источник скрипта: аргумент командной строки (путь к .luau) или встроенный демо.
    let arg = std::env::args().nth(1);

    // Debug: читаем из файла и следим за ним (hot reload при сохранении).
    #[cfg(debug_assertions)]
    let (src, watch): (String, Option<PathBuf>) = {
        let default = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/window.luau"));
        let path = arg.as_deref().map(PathBuf::from).unwrap_or(default);
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("Не удалось прочитать скрипт {path:?}: {e}"));
        (src, Some(path))
    };
    // Release: встроенный скрипт / аргумент, без слежения.
    #[cfg(not(debug_assertions))]
    let (src, watch): (String, Option<PathBuf>) = match arg {
        Some(path) => (
            std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("Не удалось прочитать скрипт {path}: {e}")),
            None,
        ),
        None => (include_str!("../ui/window.luau").to_string(), None),
    };

    // Библиотека сама: создаёт Luau-рантайм, исполняет скрипт, поднимает окно
    // и рендерит дерево виджетов каждый кадр (ошибки не глотаются).
    if let Err(e) = luau_ui::run(&src, watch.as_deref()) {
        eprintln!("[luau_ui] Ошибка запуска: {e}");
        std::process::exit(1);
    }
}
