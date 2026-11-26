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

## Mouse

The toolbar runs every command. Click an expression to select it, double-click to edit, click its dot to show or hide it, and scroll over the list to move the selection. On the graph, drag to pan and scroll to zoom at the pointer.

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
| `Shift`+arrows / `PgUp` `PgDn` | Pan half a screen |
| `+` / `-` | Zoom in / out (around the view center) |
| `b` | Set exact view bounds (`x_min x_max y_min y_max`) |
| `0` / `r` | Reset the view |
| `g` | Toggle the grid |
| `w` / `Ctrl+S` | Save (asks for a path if the project has none) |
| `W` | Save as |
| `o` | Open a `.graph` project |
| `i` | Import a CSV dataset |
| `x` | Export graph data as CSV |
| `v` | Export the view as SVG |
| `q` / `Ctrl+C` | Quit (press twice with unsaved changes) |

Path prompts: typing replaces the suggested path; `←` `→` or `Backspace` edit it. `~/` is expanded. If the target file already exists, `Enter` warns and a second `Enter` overwrites it. Resizing the terminal keeps the x-range and the 1:1 unit ratio.

## File formats

- **`.graph`**: native, versioned, human-readable TOML. Stores expressions, datasets, colors, visibility, view bounds and grid setting. Files with an unsupported `version`, invalid bounds, bad colors or non-finite dataset values are rejected with an error message and the open project is left untouched. Files are written atomically (temporary file, then rename).
- **CSV import**: one `x,y` pair per row; extra columns are ignored only if numeric, a single column is plotted against its row index, and a non-numeric first row is treated as a header. The view is fitted to the imported data.
- **CSV export**: `series,x,y` rows for every visible series. Expressions are sampled at 1000 points across the current x-range.
- **SVG export**: the current view as an 800×600 vector image with grid, axes, labels and a legend on a dark background. Hidden series and invalid expressions are omitted.

## Known limitations

- Expressions are functions of `x` only; implicit equations, inequalities and parametric or polar plots are not supported.
- Curves are drawn with braille characters, so resolution is limited by the terminal; a truecolor terminal is required for the intended colors.
- Zoom is centered on the view; use `b` or panning to reach a specific region.

## Development

```bash
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets
```
