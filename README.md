# memtemp

A btop-style Linux system monitor TUI written in Rust, with a dedicated dashboard for every part of your system: processes, temperature, and usage. It reads `/proc` and `/sys` directly — no daemon, no root required.

## Dashboard

A single combined view: CPU history and per-core bars, GPU/VRAM, RAM/swap, live disk I/O, network RX/TX with per-interface rates, temperature, mounts, and a process table (sortable, searchable, with details and signal sending).

## Controls

### Keyboard
| Key | Action |
| --- | --- |
| `q` / `Esc` | Quit (or close a menu) |
| `j` / `k` / `↑` / `↓` | Move process selection |
| `PgUp` / `PgDn` | Move 10 processes |
| `/` | Search processes (name, command, user, PID) |
| `s` | Open the sort menu |
| `R` | Reverse the current sort |
| `Ctrl+d` / `Delete` | Send a signal to the selected process |
| `r` | Force an immediate refresh |
| `+` / `-` | Change refresh interval (200–5000 ms) |
| `?` | Help |

### Mouse
- Click a process row to select it (double-click for details).
- Scroll the wheel over the process table to move the selection.
- Click sort/signal menu entries to choose them; click outside to cancel.
- Click `-` / `+` in the footer to change refresh speed, `?` for help, `quit` to exit.

## Build & run

The Rust toolchain lives under `/home/yash/Games/rust`, outside your home directory:

```bash
export RUSTUP_HOME=/home/yash/Games/rust/rustup
export CARGO_HOME=/home/yash/Games/rust/cargo
export PATH="$CARGO_HOME/bin:$PATH"

cargo build --release
./target/release/memtemp
```

Or just use the launcher:

```bash
./run.sh
```

Debug build: `cargo run`

## Requirements

- Linux (reads `/proc` and `/sys`)
- A terminal with Unicode and 256-color support

## Notes

- CPU percentages are computed from jiffie deltas between refreshes; process CPU is relative to one core (like htop).
- The process highlight follows a PID, so re-sorting or refreshing keeps the same process selected. Clicking outside a menu dismisses it.
- Temperature sensors are discovered at startup and tracked over a rolling ~2-minute window.
- Sending signals to processes you don't own may fail with a permission error; the app reports this in a toast.
