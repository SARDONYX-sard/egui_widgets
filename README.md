# egui_widgets

egui widgets split out of [d-merge](https://github.com/SARDONYX-sard/d-merge)'s GUI so other
apps can use them.

| Crate              | What it is                                                                 |
| ------------------ | -------------------------------------------------------------------------- |
| `egui_code_editor` | A language-agnostic code editor: highlighting, diagnostics, hover, completion, Vim keymap (`vim` feature) |
| `egui_dock_area`   | Groups of tabs to split, merge and drag out in a window, as VS Code's editor groups |
| `egui_glass`       | Glass surfaces, animated controls, window chrome and palettes              |
| `egui_widgets`     | Glass forms, menus, editor controls, Markdown and notifications   |
| `egui_tree`        | Keyboard-driven trees and lists, as VS Code's explorer                     |

```toml
[dependencies]
egui_code_editor = { git = "https://github.com/SARDONYX-sard/egui_widgets", rev = "<sha>", features = ["vim"] }
```

```sh
cargo run -p egui_code_editor --example vscode --features vim
cargo run -p egui_dock_area --example editors
cargo run -p egui_tree --example tree
```

egui 0.38.

## egui_glass

Glass widgets, window chrome, palettes and backdrop support from
[SARDONYX-sard/moon_vfs](https://github.com/SARDONYX-sard/moon_vfs) (MIT OR Apache-2.0).
Use `egui_glass::widgets::tabs` with a mutable page enum and a slice of
`(page, label)` pairs. `widgets::surface` creates a translucent egui frame.
Use `egui_widgets::glass` for searchable combo boxes, form fields, sortable
headers, menus and confirmation dialogs. Call `Palette::install` when the theme
changes. The older `shadcn` module remains available for existing consumers.

## License

MIT. The egui_glass crate is available under MIT OR Apache-2.0.
