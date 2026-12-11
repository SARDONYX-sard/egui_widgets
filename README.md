# egui_widgets

egui widgets split out of [d-merge](https://github.com/SARDONYX-sard/d-merge)'s GUI so other
apps can use them.

| Crate              | What it is                                                                 |
| ------------------ | -------------------------------------------------------------------------- |
| `egui_code_editor` | A language-agnostic code editor: highlighting, diagnostics, hover, completion, Vim keymap (`vim` feature) |
| `egui_widgets`     | shadcn-styled controls, mini Markdown, notifications, tabs, activity bar   |
| `egui_tree`        | Keyboard-driven trees and lists, as VS Code's explorer                     |

```toml
[dependencies]
egui_code_editor = { git = "https://github.com/SARDONYX-sard/egui_widgets", rev = "<sha>", features = ["vim"] }
```

```sh
cargo run -p egui_code_editor --example vscode --features vim
cargo run -p egui_tree --example tree
```

egui 0.38.

## License

MIT
