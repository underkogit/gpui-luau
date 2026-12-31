//! Демо-приложение `luau_ui`: исполняет .luau-скрипт (модель UI на Luau) и
//! рендерит его дерево виджетов через движок (egui/eframe).
//!
//! Весь eframe-обвязку (включая обходные пути скрытого окна eframe/winit)
//! инкапсулирует библиотека: `luau_ui::run` / `luau_ui::LuauApp`.
//!
//! Запуск:
//!   * `cargo run -p luau_ui_app`              — встроенный демо-скрипт;
//!   * `cargo run -p luau_ui_app -- путь.luau` — свой .luau-скрипт.

fn main() {
    // Источник скрипта: аргумент командной строки (путь к .luau) или встроенный демо.
    let src = match std::env::args().nth(1) {
        Some(path) => std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("Не удалось прочитать скрипт {path}: {e}")),
        None => include_str!("../ui/window.luau").to_string(),
    };

    // Библиотека сама: создаёт Luau-рантайм, исполняет скрипт, поднимает окно
    // и рендерит дерево виджетов каждый кадр (ошибки не глотаются).
    if let Err(e) = luau_ui::run(&src) {
        eprintln!("[luau_ui] Ошибка запуска: {e}");
        std::process::exit(1);
    }
}