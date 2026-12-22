# Bubble for Todoist: visual design

Version 0.1 of the visual design, written on 2026-12-15 with the project owner. It completes `docs/specs.md`, which defines the windows, their layout and their behavior; this document defines how they look.

Code tokens: `crates/app/src/theme.rs`. Every token below exists there under the same name, with a light and a dark value; a change to one is made in both, in the same change. Components use tokens only, never a raw color, size, radius or shadow. The shared components live in `crates/app/src/widgets.rs`; `todoist-bubble --gallery` shows each of them in every state, the bubble and the panel in their states, the hotkey overlay with a keyboard-selected row, the bubble menu, the tray icon variants, the first-run and error windows, and every token, in light and dark, in English and French; `todoist-bubble --demo` runs the real bubble, panel, hotkey overlay, tray icon and menus with sample tasks.

Mockups: the canvas "Bubble for Todoist UI mockups" (`https://claude.ai/artifact/ThczKjvbUTeo1X2BotE8BR`, private to the owner). Mockup icons are hand-drawn stand-ins for the Phosphor icons named below.

## Subject

A quick-glance Todoist companion parked at the edge of a Windows or Linux desktop, opened many times a day for a few seconds by someone who already lives in Todoist.

## Source of identity

Todoist's list habits make the overlay instantly familiar: round checkboxes colored by priority, flat rows separated by hairlines, a quiet meta line, due dates colored by how close they are. The application's own identity comes from the bubble, a physical-feeling graphite object on the screen edge that the panel grows out of. Todoist's brand red, logo and exact look are not used, so the application never passes as a Doist product (`docs/specs.md`, sections 1 and 11).

## Palette

Neutrals are warm, tinted slightly toward the graphite accent; there is no pure gray. Color is spent on meaning only: priorities, dates, the badge and the status marks. The accent is graphite, so it never competes with them.

| Token            | Light     | Dark      | Role                                                                     | Why                                                                    |
| ---------------- | --------- | --------- | ------------------------------------------------------------------------ | ---------------------------------------------------------------------- |
| `surface`        | `#FDFCFB` | `#1E1C1A` | Window background                                                        | Warm white, warm near-black                                            |
| `surface_sunken` | `#F5F3F0` | `#171614` | Inputs, editor area, hover, selected menu item                           | One step below the surface                                             |
| `surface_raised` | `#FDFCFB` | `#262421` | Menus, dropdowns, keyboard-selected row in dark                          | In dark mode depth comes from lighter surfaces                         |
| `hairline`       | `#E9E6E2` | `#34312D` | Row separators, window borders                                           | Separates without boxing                                               |
| `border_control` | `#DCD8D3` | `#4A4642` | Field and button borders                                                 | Visible on the sunken editor area                                      |
| `text`           | `#1F1D1B` | `#EEEBE7` | Titles, body text                                                        | 16.4:1 and 14.3:1 on `surface`                                         |
| `text_muted`     | `#6E6963` | `#A39D96` | Meta line, section dates, placeholders, footer                           | 5.3:1 and 6.3:1 on `surface`                                           |
| `accent`         | `#2B2926` | `#E6E2DD` | Bubble, active tab underline, focus ring, primary button, checked switch | Graphite: calm, distinct from Todoist red                              |
| `on_accent`      | `#FFFFFF` | `#1F1D1B` | Text and icons on `accent`                                               | 14.5:1 and 13.0:1                                                      |
| `priority_1`     | `#CF3F37` | `#E8675F` | p1 checkbox ring and fill                                                | Todoist semantics, own values                                          |
| `priority_2`     | `#C46A0A` | `#F09A3E` | p2 checkbox ring and fill                                                |                                                                        |
| `priority_3`     | `#2F6FD6` | `#6F9BEA` | p3 checkbox ring and fill                                                |                                                                        |
| `priority_4`     | `#8A847D` | `#7D7770` | p4 checkbox ring (no fill)                                               | 3.6:1 and 3.8:1, enough for a UI component                             |
| `date_overdue`   | `#BF3830` | `#E8675F` | Overdue dates and times                                                  | 5.35:1 light, 4.95:1 on a hovered row                                  |
| `date_today`     | `#187A42` | `#4CC07F` | Times of tasks due today                                                 | 5.25:1 and 7.4:1                                                       |
| `date_tomorrow`  | `#A65808` | `#E8A04A` | Tomorrow; failed changes entry                                           | 5.09:1 and 7.7:1                                                       |
| `date_week`      | `#7A4FC9` | `#A78BEA` | The rest of the next 7 days                                              | 5.4:1 and 6.1:1                                                        |
| `badge`          | `#CF3F37` | `#CF3F37` | Bubble count badge                                                       | Same in both themes: the badge sits on the desktop, not on our surface |
| `on_badge`       | `#FFFFFF` | `#FFFFFF` | Badge number                                                             | 4.75:1                                                                 |
| `status_offline` | `#8A847D` | `#8A847D` | Offline dot on the bubble and the tray icon                              | A defined state (spec 4.2)                                             |
| `status_failed`  | `#C46A0A` | `#C46A0A` | Failed-changes dot, warning icons                                        | A defined state (spec 4.2)                                             |
| `danger`         | `#BF3830` | `#E8675F` | Sign out, Discard, the sign-in error line, authentication error dot      | Never a filled button; 5.36:1 and 5.29:1 on `surface`                  |

Checkbox fill: the priority color at 12% opacity in light mode and 14% in dark mode for p1 to p3; when a task is being completed, the full priority color with a check in `surface`.

Accent budget: per window, the accent appears on at most the focus ring, the active tab underline, one primary button and checked controls. It is never used for decoration.

## Typography

| Family                                                                                                                                                                                                                               | Token     | Use        | Why                                          |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------- | ---------- | -------------------------------------------- |
| System UI font, loaded at runtime: Segoe UI Variable Text on Windows, or Segoe UI where it is absent (Windows 10); the desktop's default UI font on Linux, found through fontconfig, with Noto Sans then egui's default as fallbacks | `font_ui` | Everything | Owner decision: native feel, nothing bundled |

Two weights only, regular and semibold. On Windows both come from the variable Segoe UI Variable file, at weights 400 and 600 and its Text optical size; with a static family, the app loads its regular and semibold files (`segoeui.ttf` and `seguisb.ttf` for Segoe UI). The Phosphor icon font is a family of its own and never stands in for a text glyph.

| Token               | Size | Line height | Weight                    | Use                                                         |
| ------------------- | ---- | ----------- | ------------------------- | ----------------------------------------------------------- |
| `type_window_title` | 16   | 22          | semibold                  | First-run heading                                           |
| `type_quick_add`    | 15   | 22          | regular                   | Quick-add input                                             |
| `type_task`         | 14   | 20          | regular                   | Task title, editor title field, failed change task          |
| `type_control`      | 13   | 18          | regular                   | Description, buttons, menus, settings labels                |
| `type_section`      | 13   | 18          | semibold                  | Tabs, section headers, settings group titles, button labels |
| `type_meta`         | 12   | 16          | regular                   | Meta line, section dates, footer, field labels, captions    |
| `type_meta_strong`  | 12   | 16          | semibold                  | Failed changes entry in the footer                          |
| `type_badge`        | 11   | 14          | semibold, tabular figures | Badge, keyboard keys                                        |

Sizes are in logical pixels and follow the OS display scaling. Counts use tabular figures where the font draws them by default: egui cannot turn on an OpenType feature such as `tnum`.

## Spacing and density

Comfortable density, close to Todoist: two-line task rows of about 52 px, so about 8 tasks show in the default 380×560 panel.

| Token      | Value | Use                                                     |
| ---------- | ----- | ------------------------------------------------------- |
| `space_1`  | 2     | Title to meta line                                      |
| `space_2`  | 4     | Icon to its text, field label to field                  |
| `space_3`  | 6     | Section header bottom padding                           |
| `space_4`  | 8     | Row vertical padding, gaps between buttons              |
| `space_5`  | 10    | Checkbox to text, items of the meta line, editor fields |
| `space_6`  | 12    | Quick-add block padding                                 |
| `space_7`  | 14    | Panel horizontal padding, section header top padding    |
| `space_8`  | 16    | Hotkey overlay padding, settings groups                 |
| `space_9`  | 20    | Gap between tabs, settings horizontal padding           |
| `space_10` | 24    | First-run window padding                                |

Fixed heights: quick-add input 40 (48 in the hotkey overlay), tab bar 40, footer 36, footer entry 26 (`footer_button_height`), settings rows 40, buttons 28 to 32, editor fields 34, checkbox 18, date picker days 28 under a 20 px weekday row (`picker_weekday_height`), failed changes header 48. The editor's lists scroll past 240 (`menu_max_height`).

Fixed widths: first-run and error windows 420, settings window 480 (`settings_width`), hotkey recorder 180 (`hotkey_field_width`), log level dropdown 120 (`log_level_width`).

## Radius

| Token            | Value | Applies to                                                            |
| ---------------- | ----- | --------------------------------------------------------------------- |
| `radius_round`   | full  | Bubble, checkboxes, badge, status dots, switches                      |
| `radius_window`  | 10    | Panel, hotkey overlay, settings and first-run windows                 |
| `radius_menu`    | 8     | Menus, dropdowns                                                      |
| `radius_control` | 6     | Inputs, buttons, segmented controls, keyboard-selected row            |
| `radius_inner`   | 4     | Segmented items, keyboard keys, menu item highlight, label checkboxes |

Labels are plain text with a tag icon, never colored chips.

## Elevation

Each level combines a tight and a diffuse shadow, tinted with the text color in light mode and black in dark mode. Nothing inside a window has a shadow except menus and dropdowns.

| Token                 | Light                                                     | Dark                                                | Applies to                          |
| --------------------- | --------------------------------------------------------- | --------------------------------------------------- | ----------------------------------- |
| `shadow_window`       | `0 1 2 rgba(31,29,27,.10)` + `0 10 28 rgba(31,29,27,.20)` | `0 1 2 rgba(0,0,0,.40)` + `0 10 28 rgba(0,0,0,.50)` | Panel, settings, first run          |
| `shadow_overlay`      | `0 1 2 rgba(31,29,27,.10)` + `0 16 40 rgba(31,29,27,.24)` | `0 1 2 rgba(0,0,0,.40)` + `0 16 40 rgba(0,0,0,.55)` | Hotkey overlay                      |
| `shadow_bubble`       | `0 1 2 rgba(31,29,27,.20)` + `0 6 16 rgba(31,29,27,.25)`  | `0 1 2 rgba(0,0,0,.45)` + `0 6 16 rgba(0,0,0,.45)`  | Bubble                              |
| `shadow_bubble_hover` | `0 1 2 rgba(31,29,27,.24)` + `0 8 20 rgba(31,29,27,.32)`  | `0 1 2 rgba(0,0,0,.50)` + `0 8 20 rgba(0,0,0,.55)`  | Bubble under the pointer or dragged |
| `shadow_menu`         | `0 1 2 rgba(31,29,27,.10)` + `0 8 20 rgba(31,29,27,.18)`  | `0 1 2 rgba(0,0,0,.40)` + `0 8 20 rgba(0,0,0,.50)`  | Dropdowns, the bubble menu          |

Implementation notes: egui's `Frame` takes a single `Shadow`, so the second layer is painted separately. A shadow outside a borderless window needs a transparent margin around it: 24 px around the bubble disc, 40 px around the panel, 56 px around the hotkey overlay and 28 px around the bubble menu hold `shadow_bubble_hover`, `shadow_window`, `shadow_overlay` and `shadow_menu` (`bubble_margin`, `window_margin`, `overlay_margin`, `menu_margin`). On Windows, clicks in that margin reach the window below because mouse passthrough is toggled from the pointer position, and the window frame is removed so that nothing outlines the margin (`docs/specs.md`, section 11). Checked on Windows and on Linux (X11 and XWayland) in the window spike.

## Motion

Motion only answers a user action; nothing moves on its own.

| Moment                         | Motion                                                                                        |
| ------------------------------ | --------------------------------------------------------------------------------------------- |
| Panel or hotkey overlay opens  | 120 ms ease-out fade, scale from 0.98 toward the bubble, the tray corner or the screen center |
| Panel or hotkey overlay closes | 80 ms fade                                                                                    |
| Task completed                 | Strike-through and muted title for 1.5 s, then the row collapses in 120 ms                    |
| Tab switch, hover, menus       | Instant                                                                                       |

When the OS turns animations off (Windows "Animation effects", GNOME "Animations"), every transition is instant; the 1.5 s strike-through stays, since it is feedback, not animation. The setting is read once at startup (`docs/specs.md`, section 4.13).

The panel scales from the middle of its edge facing the bubble, at the bubble's height, or, opened from the tray, from the corner of the work area it sits in; the hotkey overlay scales from its center. Their windows open and close at once, only their content moves. Tokens: `motion_open`, `motion_close` and `motion_open_scale`; `motion_completed` and `motion_collapse` for a completed task.

## Icons

Phosphor, through the `egui-phosphor` crate: the regular weight, and the fill weight for the p1 to p3 priority flags. Default size 16 px; in meta lines 13 px for the date, time and recurring icons, `space_2` from their text, and 12 px for the label, parent and project icons, `space_1` from their text; 14 px in the footer; always in the text color of their context.

| Use                                 | Phosphor icon                                     |
| ----------------------------------- | ------------------------------------------------- |
| Quick-add                           | `Plus`                                            |
| Due date, date picker               | `CalendarBlank`                                   |
| Time (Upcoming rows)                | `Clock`                                           |
| Recurring                           | `Repeat`                                          |
| Label                               | `Tag`                                             |
| Project                             | `Hash`                                            |
| Parent task hint                    | `ArrowElbowDownRight`                             |
| Settings                            | `SlidersHorizontal`                               |
| Synced, offline, never synced       | `CloudCheck`, `CloudSlash`, `CloudSlash`          |
| Pending change, syncing             | `ArrowsClockwise`                                 |
| Failed change, authentication error | `Warning`                                         |
| Priority                            | `Flag` (filled for p1 to p3, outline for p4)      |
| Back, dropdowns, close, checks      | `CaretLeft`, `CaretDown`, `CaretUp`, `X`, `Check` |
| Date picker months                  | `CaretLeft`, `CaretRight`                         |

The application mark is our own: a rounded check with a small dot, in `on_accent` on an `accent` disc. It is the bubble, the tray icon and the window icon. It never resembles the Todoist logo.

Window icon: the tray icon without its status dot, in the theme's colors, given to every window; the windows with a taskbar entry (first run, error, settings) show it in the taskbar and in Alt+Tab, and follow a theme change at once. The viewports get it at 64 px (`window_icon_size`), which X11 window managers scale; on Windows, both icon sizes are drawn again at each window's DPI.

Packaged icon: the executable, the installer, the Start menu entry, the installed apps list and the Linux packages show an icon that cannot follow the theme. It is the mark in the light theme's `on_accent` on the light theme's `accent` disc, inside a ring in the dark theme's `accent` (`#E6E2DD`), so that it reads on light and dark backgrounds (owner decision on 2026-12-21). Its only source is `crates/app/assets/todoist-bubble.svg`, a 48-unit square: the ring is the full disc, 2 units wide, around a graphite disc of radius 22; the mark fills the 24-unit square at the center, as in the bubble. A test checks it against the mark's geometry and the color tokens.

## Components

- Bubble: `accent` disc of 40, 52 or 64 px with the application mark at half its diameter (`bubble_mark_ratio`); badge on its top-right edge, `badge` with a 2 px ring in `surface` (`mark_ring_width`), `99+` above 99, 20, 22 or 24 px high for S, M and L (`badge_height_s`, `badge_height_m`, `badge_height_l`) with `space_3` side padding, sticking out 3 px from the disc's bounding square (`badge_offset`); status dot of 14 px (`status_dot_size`) at its bottom-right with the same ring, sticking out 1 px (`status_dot_offset`): `danger` while Todoist refuses the token, over `status_failed` when changes failed, over `status_offline`. Hover: pointing-hand cursor and `shadow_bubble_hover`, kept while dragged. Pressed: the disc darkened 4% toward black (`bubble_pressed_darken`).
- Tray icon: drawn by the application at startup, anti-aliased, in the theme's colors like the bubble, at the size of the notification area's icons (the system's small icon size on Windows, 16 px at 100 %; 32 px on Linux). An `accent` disc fills the icon, with the application mark at half its diameter (`tray_mark_ratio`); when a status applies, a dot in the bubble's status color at the bottom-right corner, inside a transparent ring cut out of the disc. Sizes are given for a 16 px icon (`tray_icon_size`) and scale with it: dot 7 px (`tray_status_dot_size`), ring 1 px (`tray_status_ring_width`). No badge: the count is in the tooltip. The tray menu is a native OS menu: only its content and order are ours; the hotkey shows as the Quick add item's accelerator.
- Bubble menu: drawn by the application, as the dropdown's open list: `surface_raised`, `radius_menu`, `shadow_menu` and a `hairline` border, inset by 4 px, 28 px items in `type_control`, as wide as the widest item. A separator is a `hairline` with `menu_separator_gap` above and below. The item under the pointer or chosen with the arrow keys is `surface_sunken` with `radius_inner`. Show bubble shows `Check` at its right end when on; Quick add shows the hotkey in `text_muted` at its right end, `space_9` at least after its label. It opens at the pointer, flipped to the left or upward when it would leave the work area.
- Hotkey overlay: the panel's content in a `surface` window with `radius_window`, a `hairline` border and `shadow_overlay`; the quick-add input is 48 px high in a block padded `space_8` on its top and sides.
- Quick-add input: in the panel, a `surface_sunken` field 40 px high with `radius_control`, `space_6` from the panel's top and sides and `space_4` above the tabs; a 16 px `Plus` in `text_muted`, `space_4` before the `type_quick_add` text; a `hairline` border, replaced by the 2 px `accent` ring while it has focus. Its label is hidden but present for screen readers; the placeholder shows an example in the Todoist account's language after a prefix in the UI language, never the label.
- Panel: `surface` with `radius_window`, a `hairline` border and `shadow_window`. A 5 px band inside its visible edges resizes it (`resize_band`), with the matching resize cursor; the corners take 15 px of each edge.
- Tabs: semibold labels with a muted count, a pointing-hand cursor on hover; the active tab has `text` color and a 2 px `accent` underline (`tab_underline`). Before the first lists arrive, the tabs show no count. In the hotkey overlay, while the keyboard is on the tabs, the active tab has the 2 px `accent` ring with `radius_control`, inset `space_2` from the tab bar's top and bottom.
- Section header: `type_section` name followed by the date, or the Pending section's subtitle, in `type_meta`, baseline-aligned.
- Task row: checkbox, a 1.5 px ring (`checkbox_ring_width`), then the title on one line with ellipsis, then the meta line: date or time in its date color, recurring icon, labels, parent hint, and the project pushed to the right. Overdue rows show `Yesterday` or the date in `date_overdue` with `CalendarBlank`; Today rows the time in `date_today` with `CalendarBlank`; Upcoming rows the time with `Clock`, in `date_tomorrow` for tomorrow and `date_week` after. When the meta line is too narrow, the parent hint is shortened with an ellipsis down to 48 px, then dropped, then the labels go from the last one. A row whose change waits for Todoist shows `ArrowsClockwise` and "Waiting to sync" in `text_muted` after the date and the recurring icon, kept like them when the line is narrow. A due date Todoist has not parsed yet replaces the date and the recurring icon: `ArrowsClockwise` and the raw text in `text_muted`, without "Waiting to sync". Hairline below. Hover: `surface_sunken`, the pointer kept an arrow; a click opens the editor. Keyboard selection, in the hotkey overlay: 2 px `accent` outline inside the row, with `radius_control`, over a `surface_raised` fill in dark mode; the list scrolls to keep the row in view. A row of the Pending section has neither hover nor editor.
- Checkbox: it takes clicks over `checkbox_size` plus `space_2` on each side, with a pointing-hand cursor. On hover, a check `check_mark_size` wide in the priority color, as thick as the ring, previews the completion. Completing, the ring fills with the full priority color and the check turns `surface`, `check_mark_width` thick; the title turns `text_muted` and struck through, then the row collapses (Motion). Keyboard focus: the 2 px `accent` ring around the checkbox.
- Pending task (a quick-add Todoist has not created yet): a `priority_4` ring dashed with `checkbox_dash` dashes and `checkbox_dash_gap` gaps, raw text in `text_muted`, meta line "Not parsed yet" with `ArrowsClockwise`, both `text_muted`; its checkbox completes it like any row.
- Inline editor: the row expands into a `surface_sunken` block padded `space_6` at the top and `space_7` on the sides and bottom, with a hairline below; labelled fields `space_5` apart, in this order: Title (`type_task`), Description (`type_control`, 2 to 6 lines, then it scrolls: `description_min_lines`, `description_max_lines`), then a two-column grid, `space_5` apart, of Due date and Priority, then Project and Labels. On the sunken block, fields, closed lists, priority buttons and the secondary button rest on `surface` instead of `surface_sunken`. Bottom line, `space_2` lower: the key hint "Enter saves, Esc cancels" in `type_meta` and `text_muted` on the left; compact Cancel (secondary) and Save (primary) on the right, `space_4` apart, Save disabled while the title is blank.
- Due date field: a text field with a 28×26 calendar button (`field_button_size`) inset at its right end, `CalendarBlank` in `text_muted`, `text` with `surface_sunken` and `radius_inner` on hover; the date picker opens under the field.
- Priority buttons: four buttons `space_2` apart, as high as a field, each a 13 px `Flag` and the number in `type_meta`, both in the priority color, `text_muted` for p4; the flag filled for p1 to p3 and outlined for p4. The selected one has a 1.5 px `accent` border (`selected_border_width`) and a semibold number; hover `hairline`. Screen readers read them as radio buttons named "Priority 1" to "Priority 4", also their tooltip.
- Editor lists: closed, Project shows `Hash` and the project name and Labels shows `Tag` and the first label followed by `+N` for the others, or "No labels" in `text_muted`, both 12 px icons in `text_muted` with `CaretDown` at the right end; the open list draws its field with the focus ring. The open list is the dropdown's, as wide as its field, below it or above it when the panel has no room below, inside the panel: projects are indented by `space_6` per level and the current one shows `Check`; each label has a 14 px square checkbox (`menu_checkbox_size`) with `radius_inner`: a 1.5 px `priority_4` border, or an `accent` fill with an `on_accent` check `menu_check_mark_size` wide; the labels list stays open while labels are toggled. A long name ends with an ellipsis.
- Date picker: in the dropdown's open-list frame, under or above the due date field: a header with `CaretLeft` and `CaretRight` buttons, 28 px square, around the month and year in `type_section`; the weekday initials in `type_meta` and `text_muted`; six weeks of days 32 px wide (`picker_cell_width`) in `type_control`, other months' days in `text_muted`, today semibold in `date_today`, the selected day semibold in `on_accent` on `accent` with `radius_inner`, hover `surface_sunken`; then the Time label and field, `surface_sunken` with its border, a `danger` border when the time typed is not one; for a recurring task, a 14 px `Warning` in `status_failed` and the warning in `type_meta` below.
- Empty states: an Upcoming day with no task shows "Nothing due" in `type_control` and `text_muted` under its header. An empty Today tab shows "Nothing left for today." in `text_muted`, centered 40 px below the tabs (`empty_state_padding_y`), with a secondary "See upcoming tasks" button under it.
- Footer: a `hairline` above, the sync status on the left in `type_meta` and `text_muted`: `CloudCheck` "Synced at …", `ArrowsClockwise` "Syncing…", `CloudSlash` "Offline" or "Offline, N changes queued", `CloudSlash` "Not synced yet", and `Warning` in `status_failed` "Authentication error"; the "N failed changes" entry at the right end, before the settings button: a button 26 px high with `space_4` side padding, a 14 px `Warning` and the text in `type_meta_strong`, both `date_tomorrow`, `surface_sunken` with `radius_control` on hover; the status ends with an ellipsis before it. In the hotkey overlay, the keyboard on the entry draws the 2 px `accent` ring around it. The settings button is at the right end: a 26 px square with a 14 px `SlidersHorizontal` in `text_muted`, `surface_sunken` with `radius_control` and a pointing-hand cursor on hover.
- Failed changes list: replaces the quick-add input, the tabs and the list, above the footer; a 48 px header with a 32 px `CaretLeft` back button, the title "Failed changes" in `type_section` and the count in `type_meta` and `text_muted`, a hairline below. One card per task, padded `space_6` and `space_7`, with a hairline below: the task in `type_task` (`text_muted` for an unknown task), then for each failed change its kind in `type_meta` and `text_muted` and, under it, the error in `type_meta` after a 14 px `Warning` in `status_failed`; then Discard, a text button in `type_section` and `danger`, on the left, and a compact secondary Retry on the right.
- Settings window: the first-run window's frame and close button, 480 px wide with `space_9` side padding, the title in `type_window_title`; a write failure shows under it in `type_meta` and `danger`. Groups (Account, General, Appearance, Advanced) start with their title in `type_section` and `text`, `space_8` below what comes before. The credit line with the version ends the window, `space_8` below the last group.
- Settings rows: 40 px high, the label in `type_control` and `text` on the left, the control (switch, segmented control, dropdown, recorder, compact secondary button) on the right, centered vertically, a hairline below. An error about the row shows under it in `type_meta` and `danger`, `space_4` above the hairline. The API token row shows the mask and the token's last 4 characters in `type_control` and `text_muted`, `space_4` left of a compact secondary Replace. Sign out (a `danger` text button) and Open logs folder (a `text` text button) have their own row, their label aligned with the labels.
- Sign-out confirmation: replaces the Sign out row, as tall as its text with `space_5` above and below and at least 40 px: the message in `type_control` and `text` on the left, wrapped, then a compact secondary Cancel and the `danger` Sign out text button on the right, `space_4` apart.
- Text button: `type_section` label in `danger` or `text`, `space_3` side padding, 28 px high, `surface_sunken` with `radius_control` and a pointing-hand cursor on hover; keyboard focus draws the 2 px `accent` ring.
- Hotkey recorder: a field 180 px wide, `surface_sunken` with its `border_control` border, the hotkey centered in `type_control` and `text`; while recording, "Press a shortcut…" in `text_muted` and the 2 px `accent` ring, which keyboard focus also draws.
- Buttons: 32 px high (28 px compact), 12 px side padding, `type_section` label, `radius_control`, as wide as their label. Primary: `accent` fill, `on_accent` label, one per window at most. Secondary: `surface_sunken` fill with a 1 px `border_control` border, `text` label.
- Interaction states: on hover the primary fill mixes 12% toward `surface` and the secondary fill turns `hairline`; pressed, the mix is 20% and the secondary fill turns `border_control`. A disabled control is drawn whole at 40% opacity. Keyboard focus adds a 2 px `accent` ring outside the control.
- Field: 34 px high, `surface_sunken` fill with a 1 px `border_control` border, replaced by the 2 px `accent` ring while it has focus; 10 px side padding, `type_control` text, placeholder in `text_muted`, `radius_control`. Its label sits `space_2` above it, in `type_meta` and `text_muted`. A field can hold a text button at its right end, such as Show/Hide in the token field: `type_control` in `text_muted`, `text` on hover.
- Switch: 36×20, `radius_round`, a 16 px knob in `surface`; the track is `priority_4` when off and `accent` when on.
- Segmented control: 28 px high, a `surface_sunken` container with a `border_control` border and `radius_control`; items are inset by 2 px, as wide as the widest label, with `radius_inner`. The selected item is `accent` with `on_accent` text; an unselected item gets a `hairline` fill on hover.
- Dropdown: closed, it looks like a field with `CaretDown` at its right end. The open list is `surface_raised` with `radius_menu`, `shadow_menu` and a `hairline` border, inset by 4 px, with 28 px items in `type_control`; the hovered item is `surface_sunken` and the selected one shows `Check` at its right end.
- Window close button: `X` at 16 px in `text_muted`, centered in a 24 px square in the top-right corner, `surface_sunken` with `radius_control` on hover.
- Link: `type_control` in `text`, always underlined, with a pointer cursor.
- Credit line: `type_meta` in `text_muted`, left-aligned; the author's name is a link in the same type and color, always underlined, with a pointer cursor.
- First-run and error windows: the heading in `type_window_title`, text in `type_control`. The sign-in error line is `type_control` in `danger`; an error detail is `type_meta` in `text_muted`, selectable, in the UI font. Connect is a primary button aligned left, as wide as its label; the credit line sits `space_8` below it. The error windows' Quit is a primary button.

## Dark mode

Surfaces get lighter as they rise: `surface_sunken` `#171614`, `surface` `#1E1C1A`, `surface_raised` `#262421`. Window edges keep a `hairline` border so the windows stay distinct on dark wallpapers. Priority and date colors are lighter and less saturated than in light mode. The bubble becomes a light graphite disc (`#E6E2DD`) with a dark mark, so it stays visible on dark wallpapers. No glow anywhere.

## Intentional exceptions

| Rule | What                                      | Why                                                                           |
| ---- | ----------------------------------------- | ----------------------------------------------------------------------------- |
| T1   | The system UI font is used for everything | Owner decision on 2026-12-15: a native feel and nothing bundled in the binary |
