# memtemp

A btop-style Linux system monitor TUI written in Rust, with a dedicated dashboard for every part of your system: processes, temperature, and usage. It reads `/proc` and `/sys` directly — no daemon, no root required.

## Dashboards

| Key | Dashboard | What it shows |
| --- | --- | --- |
| `1` | **Overview** | CPU history graph, RAM/swap gauges, network RX/TX graph with per-interface rates, live disk I/O |
| `2` | **Processes** | Task manager: PID, user, state, CPU%, MEM%, RSS, threads, command — sortable, searchable, with signal sending |
| `3` | **Temperature** | Every sensor from `/sys/class/thermal` and `/sys/class/hwmon`, with live sparklines and a combined history chart |
| `4` | **Usage** | Per-core CPU bars, detailed memory breakdown, filesystem usage table |

## Controls

### Keyboard
| Key | Action |
| --- | --- |
| `q` / `Esc` | Quit (or close a menu) |
| `1` `2` `3` `4` | Jump to a dashboard |
| `Tab` / `Shift+Tab` | Cycle dashboards |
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
- Click a dashboard tab in the header to switch views.
- Click a process row to select it.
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
- Temperature sensors are discovered at startup and tracked over a rolling ~2-minute window.
- Sending signals to processes you don't own may fail with a permission error; the app reports this in a toast.
