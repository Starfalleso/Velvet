# Velvet — Feature Ideas & Roadmap

Direction inspired by **Switchblade**: move beyond a flat list of text rows into a **fast, keyboard-first launcher with rich inline sub-views, a filterable `Ctrl+K` Actions menu, and high-craft GPUI visuals**—while staying lightweight and native to Windows 11.

---

## 1. Core UX Foundation

### View Stack & Back Navigation (`<` / `Esc`)
- Push/pop navigation so commands open full mini-views directly inside Velvet (instead of stuffing everything into a single list).
- Header shows a clean `<` back button next to the search input when inside a sub-view, which becomes context-aware (e.g., *Filter files and folders…*, *Search for a city…*, *Filter ports…*).

### Bottom Footer Bar + Filterable Actions Menu (`Ctrl+K`)
- Clean footer bar showing the active primary action (e.g., `Open ↵`, `Explore ↵`, `Copy ↵`) and `Actions Ctrl+K`.
- Pressing `Ctrl+K` opens a searchable popup menu in the bottom-right for the selected item—keeping rows uncluttered while making every item much more powerful.
- **Example app actions:** `Open`, `Run as Administrator`, `Reveal in Explorer`, `Pin / Unpin`, `Restart`, `Quit`, `Force Quit`.

### Sectioned Home View & Visual Polish
- Clear sections on the default home screen (**Pinned**, **Suggestions**, **Commands**) with subtle right-aligned shortcut keycaps.
- Matte dark surface, crisp typography, subtle borders, and smooth transitions between views and states.

---

## 2. Hero Answer Card & Natural-Language Math

Replace the cramped single-row math result with a **large, clean two-column Answer card** (e.g., `20% off 150  =  120`) directly below the search bar:
- Support natural-language expressions (`20% off 150`, `15% of 80`, `100 km to mi`, `72 f to c`, `0xff + 1`).
- Instant live updates as the query changes (with subtle numeric transition polish).
- `Enter` copies the result; `Ctrl+K` offers extra copy/format actions.

---

## 3. Signature Rich Sub-Views

### Storage Explorer (Disk Usage Sunburst)
- **Trigger:** Search `Storage` (or `st`).
- **Layout:** Folder breakdown list on the left + interactive **radial sunburst chart** on the right rendered natively in GPUI.
- **Features:** Drill down into folders (`Home → Downloads → Projects`), item counts, free disk space status bar, and footer actions (`Explore ↵`, `Reveal`, `Mark`, `Actions`).

### Ports & Processes Dashboard
- **Trigger:** `ports` / `:` (listening ports) or `kill` (running processes).
- **Why it beats Task Manager:** No need to guess what's running—opening the view shows all active listeners (`:3000 — node.exe`, `:5432 — postgres.exe`) and top RAM processes immediately, with instant fuzzy filtering.
- **Actions:** `Enter` or `Ctrl+K` to **Kill**, **Force Kill (Admin)**, **Copy PID / Port**, or **Reveal Executable**.

### Clipboard History & Snippets View
Only worth adding if it clearly beats Windows' built-in `Win+V`:
- **Trigger:** `cb ` or opt-in `Win+V` override via `WH_KEYBOARD_LL`.
- **Layout:** History list on the left + rich preview pane on the right (full multi-line text, code, color swatch, or crisp **image thumbnail + dimensions**).
- **Zero-Friction Flow:** `Enter` copies & auto-pastes into the previous window; `Shift+Enter` pastes as plain text; `Ctrl+P` pins snippets across reboots.
- **Privacy (better than Windows):** 100% local (no cloud sync), respects `CanIncludeInClipboardHistory` / `ExcludeClipboardContentFromMonitorProcessing`, plus optional auto-expire TTL and per-app blocklist.

### Optional Mini-Apps
- **Timers & Countdowns:** Quick countdowns / Pomodoro timers with native Windows toast notifications.
- **Weather:** Inline dashboard (`°C / °F` toggle, current temp, feels like / humidity / wind, hourly strip, 5-day range bars).

---

## 4. Quality-of-Life Additions
- **Custom Web Search Bangs:** Configurable prefixes in `config.toml` (`g `, `gh `, `yt `).
- **Multi-Monitor Cursor Placement:** `monitor = "cursor" | "focused" | "primary"` in `config.toml`.
- **Live Color Converter:** Swatch + Hex / RGB / HSL conversion when typing a color code.
