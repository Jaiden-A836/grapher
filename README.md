# Grapher

A lightweight, keyboard-driven graphing calculator for the terminal, inspired by Desmos. Plot several expressions at once, pan and zoom, and save, import or export your work.

## Build and run

Requires a recent stable Rust toolchain (edition 2024) and a truecolor terminal.

```bash
cargo build --release
./target/release/grapher            # new project
./target/release/grapher plot.graph # open (or create on save) a project
./target/release/grapher data.csv   # plot a CSV dataset
```

During development, use `cargo run -- [FILE]`.

## Expressions

Type `y = x^2`, `sin(x)`, `f(x) = 2x + 3` or a bare right-hand side. Implicit multiplication (`2x`, `3sin(x)`, `(x+1)(x-1)`) and `|x|` are supported.

| Kind | Supported |
| --- | --- |
| Operators | `+ - * / ^ %` and parentheses |
| Constants | `pi` (or `π`), `e`, `tau` |
| Trigonometry | `sin cos tan sec csc cot asin acos atan sinh cosh tanh asinh acosh atanh rad` |
| Powers and roots | `x^n`, `sqrt`, `cbrt`, `exp` |
| Logarithms | `ln`, `log` (base 10), `log2` |
| Other | `abs` or `\|x\|`, `sign`, `sgn`, `int`, `floor`, `ceil`, `round`, `min(a, b)`, `max(a, b)` |

Invalid input is reported under the expression and in the status line. Implicit equations such as `x^2 + y^2 = 1`, inequalities and `y` on the right-hand side are not supported.

## Shortcuts

Panel focus is the default; `Tab` switches between the expression panel and the graph.

| Key | Action |
| --- | --- |
| `a` / `n` | Add an expression |
| `Enter` / `e` | Edit the selected expression (`Enter` applies, `Esc` cancels) |
| `Space` / `t` | Show or hide the selected graph |
| `d` / `Delete` | Delete the selected expression |
| `c` | Cycle the graph color |
| `↑` `↓` / `k` `j` | Select expression (panel) or pan vertically (graph) |
| `←` `→` / `h` `l` | Pan horizontally |
| `+` / `-` | Zoom in / out |
| `0` / `r` | Reset the view |
| `g` | Toggle the grid |
| `w` / `Ctrl+S` | Save (asks for a path if the project has none) |
| `W` | Save as |
| `o` | Open a `.graph` project |
| `i` | Import a CSV dataset |
| `x` | Export graph data as CSV |
| `v` | Export the view as SVG |
| `q` / `Ctrl+C` | Quit (press twice with unsaved changes) |

Path prompts: typing replaces the suggested path; `←` `→` or `Backspace` edit it. `~/` is expanded.

## File formats

- **`.graph`**: native, versioned, human-readable TOML. Stores expressions, datasets, colors, visibility, view bounds and grid setting. Files with a newer `version` than this build understands are rejected.
- **CSV import**: one `x,y` pair per row; extra columns are ignored only if numeric, a single column is plotted against its row index, and a non-numeric first row is treated as a header. The view is fitted to the imported data.
- **CSV export**: `series,x,y` rows for every visible series. Expressions are sampled at 1000 points across the current x-range.
- **SVG export**: the current view as an 800×600 vector image with grid, axes, labels and legend.

## Development

```bash
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets
```
