# Rovik — GUI & Workspace Design Document

> **Product Summary:** Rovik is a cross-platform remote operations client. One app manages SSH servers, files (SFTP/SCP), Kubernetes clusters, containers (Docker/Podman), and databases, along with the workflows that tie them together.

This document defines the GUI architecture, UX flows, Rust UI framework selection, multi-window model, and tmux-style workspace layout for continuing the existing **Rovik** core project.

---

## 1. Rust GUI Library Selection

Because Rovik is a **DataGrip-style IDE** requiring high-density trees, virtualized tables/logs, GPU-accelerated terminals, **multiple native windows**, and **recursive split panes**, here is the comparison of leading Rust GUI options:

| Framework | Strengths | Limitations | Multi-Window | Verdict |
| :--- | :--- | :--- | :--- | :--- |
| **GPUI** (Zed) | GPU-accelerated, extreme performance, native-feeling text/terminal rendering, built for IDE-like split panes & trees. | Rapidly evolving API, Linux/macOS stronger than Windows maturity. | Excellent | **Top Choice (Long-term IDE feel)** |
| **Iced** (0.13+) | Pure Rust, Elm architecture (`Model`/`Update`/`View`), strong cross-platform support (incl. Windows), mature daemon/multi-window API. | Terminal emulation (`alacritty_terminal`) requires custom widget wiring; docking/splits are DIY. | Excellent (`iced::daemon`) | **Top Choice (Stable Pure Rust)** |
| **Slint** | Great declarative UI DSL, lightweight, native look. | Less suited for highly dynamic, recursive IDE split trees and custom terminal canvases. | Good | Not ideal |
| **Tauri v2** | Easy UI development using web tech (React/Solid + `xterm.js` + Monaco + `dockview`). | Higher RAM footprint, IPC overhead between Rust core and WebView. | Good | **Fastest Time-to-Market** |

### Recommendation

* **Pure Rust Native:** Choose **Iced** (`iced::daemon` for native multi-window) if Windows + Linux + macOS stability matters today, or **GPUI** if you want Zed-level terminal/editor performance and IDE ergonomics.
* **Pragmatic Hybrid:** If you already have complex terminal/log/workflow rendering in Rust and want IDE-grade docking (`dockview`), **Tauri v2** with a thin frontend shell over your Rust core is the fastest path.

*(The architecture below is designed to decouple the GUI state from the Rovik core so it maps cleanly to **Iced** or **GPUI**.)*

---

## 2. Core UX Flow (DataGrip-Inspired)

### 2.1 Welcome / Project Launcher Window

* Displayed when no project is open (or via `File → Open Recent`).
* Lists **Projects** (e.g., `prod-infra`, `staging-k8s`, `local-dev`).
* Actions: **New Project**, **Open Project**, **Clone/Import Project**, **Quick Connect** (ephemeral session without saving to a project).
* Each Project maps to a workspace file (e.g., `~/.rovik/projects/<name>.rovik.json` or SQLite entry) storing:
  * Connection definitions (secrets stored in OS Keychain / encrypted vault).
  * Saved workflows & snippets.
  * Last open windows, tabs, and pane split trees.

### 2.2 Main IDE Window Layout

Follows the classic DataGrip/JetBrains spatial hierarchy:

```text
+-----------------------------------------------------------------------+
| [Project: prod-infra v]   [+ New Connection]   [Search / Cmd+K] [Win] |
+-----------------+-----------------------------------------------------+
| Resource Tree   |  Tab 1: api-01 (SSH)   |  Tab 2: prod-db   |  [+]   |
| (Sidebar)       +------------------------+-------------------+--------+
|                 |                        |                            |
| ▼ prod-infra    |   Pane A               |   Pane B                   |
|   ▼ SSH         |   (SSH Terminal)       |   (K8s Pod Logs)           |
|     • api-01    |                        |                            |
|     • db-bastion|                        +----------------------------+
|   ▼ Kubernetes  |                        |   Pane C                   |
|     • prod-eks  |                        |   (SQL Query Editor)       |
|   ▼ Databases   |                        |                            |
|     • prod-db   +-----------------------------------------------------+
|   ▼ Workflows   |  Bottom Tool Window (Collapsible: Jobs / Transfers) |
+-----------------+-----------------------------------------------------+
| ● 3 Connected | SSH: 22ms | K8s: prod-eks | Active Pane: A (Zoom off) |
+-----------------------------------------------------------------------+
```

### 2.3 "New Connection" Selection Flow (DataGrip Style)

Triggered from `+ New Connection` or the sidebar `+` button:

1. **Step 1 — Select Connection Type (Grid / Filterable List):**
   * **SSH Server** (Terminal, port forwarding, jump hosts)
   * **Files / SFTP** (Dual-pane file browser, SCP/SFTP)
   * **Kubernetes Cluster** (Kubeconfig, context, namespace selector)
   * **Container Host** (Docker / Podman via Unix socket, TCP, or SSH)
   * **Database** (PostgreSQL, MySQL, SQLite, Redis, etc.)
   * **Workflow / Compound** (Chain multiple connections/tasks)
2. **Step 2 — Connection Configuration Form:**
   * Dynamically renders fields based on the selected type (Host/Port/Auth/Key/Bastion for SSH; Kubeconfig for K8s; DSN/SSL for DB).
   * Shared fields at the top: **Name**, **Color Tag / Environment** (`Prod` red, `Staging` amber, `Dev` green), **Folder/Group**.
   * **Test Connection** button (uses async Rovik core task with live status/latency).
   * **Save** / **Save & Connect**.

---

## 3. Multi-Window Architecture

* **One Project per Main Window (DataGrip model):** Opening a second project spawns a new native OS window with its own sidebar and tab bar, sharing the underlying Rovik core daemon/runtime.
* **Tear-off Tabs / Detached Windows:** Any tab or tmux pane can be dragged out (or via `Window → Move Tab to New Window`) into a standalone floating window—ideal for putting K8s logs or a database monitor on a second monitor.
* **Window Registry:** A central `WindowManager` in the GUI crate tracks `WindowId -> WindowState` (bound `ProjectId`, bounds/position, focus state).

---

## 4. Tmux-Style Workspace (Tabs & Recursive Split Panes)

Each **Tab** inside a window represents a workspace containing a **recursive binary split tree** of panes.

### 4.1 Data Model (Rust)

```rust
pub struct WorkspaceTab {
    pub id: TabId,
    pub title: String,
    pub root: PaneNode,
    pub active_pane: PaneId,
    pub zoomed_pane: Option<PaneId>, // Like tmux `prefix + z`
}

pub enum PaneNode {
    Leaf(PaneState),
    Split {
        direction: SplitDirection, // Horizontal (side-by-side) | Vertical (stacked)
        ratio: f32,                // 0.0..1.0 draggable divider
        first: Box<PaneNode>,
        second: Box<PaneNode>,
    },
}

pub struct PaneState {
    pub id: PaneId,
    pub connection_id: Option<ConnectionId>,
    pub content: PaneContent,
}

pub enum PaneContent {
    SshTerminal(SessionId),
    FileBrowser { path: String, session: SessionId },
    K8sResource { cluster: ConnectionId, view: K8sView },
    ContainerLogs { host: ConnectionId, container_id: String },
    SqlEditor { db: ConnectionId, query: String },
    WorkflowRunner { workflow_id: WorkflowId },
}
```

### 4.2 Tmux-Inspired Keyboard Shortcuts & Controls

| Action | Default Shortcut (macOS / Linux·Win) | Mouse / UI Action |
| :--- | :--- | :--- |
| Split Vertically (Left/Right) | `Cmd+D` / `Ctrl+Shift+D` | Pane header `◫` icon |
| Split Horizontally (Top/Bottom) | `Cmd+Shift+D` / `Ctrl+Shift+E` | Pane header `⬓` icon |
| Move Focus Between Panes | `Cmd+Alt+Arrows` / `Ctrl+Alt+Arrows` | Click inside pane |
| Zoom / Unzoom Active Pane | `Cmd+Shift+Enter` / `Ctrl+Shift+Z` | Pane header `⛶` icon |
| Resize Split | `Cmd+Ctrl+Arrows` | Drag split divider |
| Close Active Pane | `Cmd+W` / `Ctrl+Shift+W` | Pane header `×` icon |
| Command Palette (Quick Open) | `Cmd+K` / `Ctrl+K` | Top bar search input |

---

## 5. Integration with Existing Rovik Core

Keep the GUI crate strictly as a thin presentation layer over the existing Rovik core:

```text
rovik-workspace/
├── crates/
│   ├── rovik-core/      # Existing: SSH, SFTP, K8s, Docker, DB, Workflows
│   ├── rovik-state/     # New: Project, Connection, Tab/Pane tree serialization
│   └── rovik-gui/       # New: Multi-window UI, theme, widgets, keybindings
```

* **Async Bridge:** The GUI sends typed `Command` messages over a `tokio::sync::mpsc` channel to `rovik-core` and receives streaming `Event` updates (terminal PTY bytes, log lines, query results, connection health).
* **Zero Blocking:** All network I/O, SSH handshakes, and file transfers run strictly on the Tokio runtime; the UI thread only updates state and renders.

---

## 6. Phased Implementation Roadmap

1. **Phase 1 — Shell & Projects:** Set up `rovik-gui` with multi-window launcher, Project sidebar, and JSON/SQLite project persistence.
2. **Phase 2 — Connection Wizard:** Build the DataGrip-style connection type picker + dynamic forms for SSH, SFTP, K8s, Container, and DB with "Test Connection".
3. **Phase 3 — Tmux Split Engine:** Implement the `PaneNode` binary tree renderer, resizable dividers, focus ring, and pane zoom.
4. **Phase 4 — Panes & Workflows:** Wire live PTY terminals (SSH), file browser, log tailing (K8s/Docker), and SQL editor into `PaneContent`, plus the bottom Jobs/Transfers drawer.
5. **Phase 5 — Polish:** Detached tear-off windows, command palette (`Cmd+K`), environment color coding, and layout persistence on restart.