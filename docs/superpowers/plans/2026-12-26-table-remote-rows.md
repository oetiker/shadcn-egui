# Table with Remote Rows Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** shadcn's Table for egui, with windowed rows for local and remote data, a store without I/O, and sort, filter, hidden and moved columns as presentation.

**Architecture:** `Table` is a handle component with its own column layout. Long bodies scroll in the crate `ScrollArea` over a stretch of 40'000 points that moves along the list. `RemoteRows` is a store without egui types: the table tells it time and visible rows, the app takes its requests and hands it answers.

**Tech Stack:** Rust, egui 0.38, egui_kittest (snapshots), stylegen, icongen.

**Spec:** `docs/superpowers/specs/2026-12-26-table-remote-rows-design.md` ("design" below; rule numbers are those of its section 4.3)

## Global Constraints

- No new dependency. No transport, no async, no data work in the widget.
- The API rules (`docs/superpowers/specs/2026-10-18-api-rules.md`), the conformance rules (`2026-10-18-conformance.md`) and `plugin/skills/port-component/SKILL.md` bind every task.
- Generated files are changed through their generator only.
- Every visual value comes from a recipe or `Metrics` (`tests/tokens.rs`); a behaviour constant carries `// behaviour-ok: <reason>`.
- Existing `ScrollArea` tests and snapshots stay unchanged.
- The repository is public: no private project names or paths.
- cargo: `--jobs 4`, tests with 4 threads, under the shared lock and memory cap (agent rules). Below, `TEST <x>` means `cargo nextest run -p shadcn-egui --test <x> --build-jobs 4 --test-threads 4`, `LIB <x>` the same with `--lib <x>` as filter.
- A field or function that only a later task reads carries `#[expect(dead_code, reason = "used by Task N")]`, as `components/registry.rs` does; the task that first reads it removes the line.
- Every new submodule is declared, and its public types re-exported, in `table.rs`.
- Every task ends with `cargo fmt --all --check`, `cargo clippy -p shadcn-egui --all-targets --jobs 4 -- -D warnings`, and one commit. Every new or changed PNG is opened and looked at.
- Every public item has rustdoc with an example where it is a component; docs name each limit the design gives to the docs.

## Review Focus

1. The list becomes empty, or much shorter, while the user is far down and a row has the focus: the table shows the end or the empty text, the focus is not on a row that is gone (Task 6, Task 9).
2. Two rows with the same key, from `rows_by_key` or from a server: no panic and no endless requests; both rows show locally, the store keeps the later one (Task 7, Task 8).
3. Style, font size or window scale changes while the table stands in the middle of a long list: the first visible row stays the first (Task 6).
4. A table in a tab that is hidden for minutes and shown again: it stands at the same row, sends one request, not a burst, and no glide plays (Task 10).
5. A very small area: no room for a single row, zero width, a window lower than header plus footer: no panic, no NaN, no request loop (Task 6, Task 10).

## File Structure

| File | Content |
|---|---|
| `components/table.rs` | module docs, `Table`, `TableVariant`, `TableRecipes`, `show`, re-exports |
| `components/table/columns.rs` | `Column`, width layout (pure functions plus the memory of measured widths) |
| `components/table/row.rs` | `TableUi`, `TableRow`, `TableRowUi`, cells, row fill, AccessKit |
| `components/table/list.rs` | windowed body: `rows`, `rows_by_key`, glide, kept focus row |
| `components/table/store.rs` | `RemoteRows` and its types; no egui import |
| `components/table/remote.rs` | `remote_rows`, `RemoteRow`, placeholders |
| `components/table/view.rs` | `TableView`, `TableColumnsMenu` |
| `components/table/head.rs` | `TableHead`, `SortState`, dragging a head |
| `components/table/tab_order.rs` | screen-order Tab |
| `components/scroll_area.rs` | `show_list` (crate-internal) |
| `tests/table.rs`, `tests/table_list.rs`, `tests/table_remote.rs`, `tests/table_view.rs` | widget tests and snapshots |
| `tests/table_store/` (`main.rs`, `server.rs`) | store tests, fake server, random test |

Paths without a prefix are under `crates/shadcn-egui/src/` or `crates/shadcn-egui/`.

---

## Step 1: static Table

### Task 1: Recipes

**Files:** Modify `tools/stylegen/markers.txt`, `tools/stylegen/src/{variant,resolve,utility,model}.rs`, `tools/stylegen/tests/translate.rs`, `src/style/recipe.rs`, `src/components/shared.rs`; regenerate styles, reports, fixtures.

**Interfaces:** Produces `Style` fields `table_container`, `table`, `table_header`, `table_body`, `table_footer`, `table_row`, `table_head`, `table_cell`, `table_caption`, `skeleton`; `Recipe::{animate_pulse, border_bottom_width}`.

Decisions:
- Marker lines: the one in design 3.2, and `skeleton.rs skeleton: cn-skeleton`.
- `data-[state=selected]:` is `SELECTED`. `has-aria-expanded:` is `EXPANDED`: the row's own flag stands for the expanded control in it.
- `[&_tr:last-child]:` (body) and `[&>tr]:last:` (footer) become rules of `table_row` under `LAST`: two `variant::CHILD_TARGETS` entries with the slot `table-row`, and `cn-table-body` and `cn-table-footer` in `resolve::CONTEXTS` with `flags: &[]`. The header sets no `LAST` on its rows, so they keep their line.
- `[&_tr]:` (header `border-b`) is ignored: "the row's own `border-b` draws the line".
- `[&:has([role=checkbox])]:` is ignored: "`Column::checkbox()` drops the padding".
- `animate-pulse` sets `animate_pulse: bool`, as `animate-spin` does: Tailwind's `pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite`, opacity 1 to 0.5 and back.
- `border-b`, `border-b-0` set the new `border_bottom_width`, as `border-t` does for the top; `RecipeBox` draws it. `border-0` under `LAST` beats the plain `border-b`.
- `caption-bottom` is ignored ("the crate puts the caption below the table"), and so is `align-middle` ("cells are centred on the row's height").

- [ ] **Step 1:** Tests in `tests/translate.rs`, one per bullet above: the class, the expected part, flag or ignore reason; `selected_beats_hover`: a row with `HOVER | SELECTED` resolves to `muted`, not `muted/50`. Run `cargo test --manifest-path tools/stylegen/Cargo.toml --jobs 4 -- --test-threads 4`: the new tests fail.
- [ ] **Step 2:** Implement; clone the pinned checkouts into the scratchpad (`references/upstream.md`, Checkouts); run `stylegen generate`.
- [ ] **Step 3:** The tests pass; `stylegen drift` prints `drift: clean`; no unsupported class for `cn-table*` and `cn-skeleton` in `tools/stylegen/reports/*.md`; `TEST recipes` and `TEST tokens` pass.
- [ ] **Step 4:** Commit `feat(stylegen): recipes of Table and Skeleton`.

### Task 2: egui_extras tables in the theme

**Files:** Modify `src/theme.rs` (`style_egui`, `set_hairline`); test `tests/theme.rs`.

**Interfaces:** Consumes Task 1's `table_row`, `table_cell`. Produces nothing for later tasks.

- [ ] **Step 1:** Failing tests: `extras_table_style` checks for every style and both modes the values of design section 5 on `Visuals::table` (`striped == false`; `hovered_row_fill` and `selected_row_fill` equal the `table_row` recipe's fills; `header_stroke` and `row_stroke` in the border role; `column_stroke` width 0; cell margin from `table_cell`); `extras_table_hairline_follows_scale`: at 1.5 pixels per point the row stroke has the width of `window_stroke`. Snapshot `extras_table` with one `TableBuilder` table.
- [ ] **Step 2:** `TEST theme` fails. Implement. `TEST theme` and `TEST theme_switch` pass.
- [ ] **Step 3:** Commit `feat: egui_extras tables look like shadcn's`.

### Task 3: Table, columns, cells

**Files:** Create `src/components/table.rs`, `table/columns.rs`, `table/row.rs`, `tests/table.rs`; modify `src/components/mod.rs`.

**Interfaces:** Produces

```rust
pub struct Table;               // new(), Default, #[must_use]; Task 13 adds the lifetime 'a
impl Table {
    pub fn columns(self, c: impl IntoIterator<Item = impl Into<Column>>) -> Self;
    pub fn caption(self, text: impl Into<WidgetText>) -> Self;
    pub fn variant(self, v: impl Into<TableVariant>) -> Self;
    pub fn id_salt(self, salt: impl Hash + Debug) -> Self;
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut TableUi<'_>) -> R) -> InnerResponse<R>;
}
#[derive(Clone, Debug, PartialEq)] pub struct Column;
impl Column {
    pub fn auto() -> Self; pub fn exact(width: f32) -> Self; pub fn remainder() -> Self; pub fn checkbox() -> Self;
    pub fn align(self, align: Align) -> Self;
    pub fn id(self, id: impl Into<String>) -> Self; pub fn name(self, name: impl Into<String>) -> Self;
}
pub struct TableUi<'a>;         // Deref/DerefMut to Ui
impl TableUi<'_> {
    pub fn header<R>(&mut self, add: impl FnOnce(&mut TableRowUi<'_>) -> R) -> InnerResponse<R>;
    pub fn row(&mut self) -> TableRow<'_>;
    pub fn footer<R>(&mut self, add: impl FnOnce(&mut TableRowUi<'_>) -> R) -> InnerResponse<R>;
}
impl TableRow<'_> { pub fn show<R>(self, add: impl FnOnce(&mut TableRowUi<'_>) -> R) -> InnerResponse<R>; }
impl TableRowUi<'_> {           // Deref/DerefMut to Ui
    pub fn head(&mut self, text: impl Into<WidgetText>) -> Option<Response>;
    pub fn text(&mut self, text: impl Into<WidgetText>) -> Option<Response>;
    pub fn cell<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>>;
    pub fn cell_span<R>(&mut self, n: usize, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>>;
}
// columns.rs, no Ui:
pub(crate) fn widths(columns: &[Column], content: &[f32], room: f32) -> Vec<f32>;
```

Decisions:
- `widths`: an exact column has its width; an auto or remainder column its content width; room left over goes to the remainder columns in equal parts, else to the auto columns in proportion to their content widths (equal parts when all are 0). With exact columns only, the rest stays empty at the right, and the row fill and lines still span the table's width.
- `TableUi { ui: &mut Ui, table: &mut TableState }`: `TableState` (`pub(crate)`) holds columns, widths, view order and part order. `TableRow` and `TableRowUi` hold a `&mut Ui` and the `&mut TableState` as separate fields, so a scroll closure can borrow the state while its own `Ui` is another one.
- A row's height is that of its tallest cell in the previous pass; when it changes, the row calls `request_discard`. So its rectangle is known before its cells run.
- Content widths are kept in `ctx.data` temp under the table's id; the first pass is invisible and calls `request_discard`. A width that grows or shrinks by more than 0.01 points asks for another pass. A `cell_span` widens its last column when its content needs more than its columns.
- Id: `ui.make_persistent_id(salt)`, default salt `"table"`. The table has one child `Ui` of its own; each cell `Ui` is built with `UiBuilder::scope_id(row_key.with(column index))`. In a static body the row key is the table's id with the part and the row's number.
- The table scrolls sideways in `ScrollArea::horizontal()` only when it is wider than its room.
- Cells are centred on the row's height; a row is as tall as its tallest cell, never below the recipe's `h-*` of a head.
- A row that ends with too few or too many columns, a part out of source order, and `Column::align(Align::Center)` are defined: the first two fail a `debug_assert!` (release: missing cells stay empty, extra ones are not drawn), the third centres.

- [ ] **Step 1:** Unit tests in `columns.rs`: `room_left_goes_to_auto_in_proportion` (contents 50 and 100, room 300: 100 and 200), `remainder_takes_all_that_is_left`, `exact_keeps_its_width`, `wider_than_room_keeps_content_widths`, `no_content_no_nan`.
- [ ] **Step 2:** Tests in `tests/table.rs`: `demo_widths_match_the_browser` (the demo of design 3.1 with upstream's seven invoices, 640 points wide, vega and nova; expected widths measured from an HTML page with the same classes and the crate's Inter font in a headless Chromium; the page goes to `tests/fixtures/table_widths.html`, the numbers and the browser version into the test; each width within 0.5 points; if no browser runs here, stop and report); `row_height_is_line_plus_padding` (nova: 37); `cells_are_centred`; `wide_table_scrolls_sideways`; `wrong_cell_count_panics_in_debug`; `parts_out_of_order_panic_in_debug`; `still_table_takes_one_pass` (second frame on: one pass, no repaint request); `two_tables_with_salts`. In `table.rs` the unit test `edit_compiles_and_changes_its_part`, as in every component.
- [ ] **Step 3:** `LIB table` and `TEST table` fail; implement; both pass.
- [ ] **Step 4:** Commit `feat: Table with column layout and cells`.

### Task 4: Row states, accessibility, looks

**Files:** Modify `table/row.rs`, `src/reference.rs` (gallery card `table_group`), `tests/table.rs`, `tests/accessibility.rs`.

**Interfaces:** Produces `TableRow::{selected(bool), expanded(bool), sense(Sense)}`; `pub(crate) struct RowInfo { index: u64, count: u64 }` that a body passes to a row for AccessKit.

Decisions:
- Fill and line through `RecipeBox::transitioned`, keyed by the row key. Hover counts while the pointer is over the row, also over a widget in it (`Ui::rect_contains_pointer` plus layer check), as CSS `:hover`.
- With a click sense: `shared::pressable(.., ActivationKeys::Enter)`; focus ring as an inset outline of the row in the crate's focus colours. The row's interaction is registered before its cells, so a widget in a cell wins the click.
- AccessKit: `Role::Table`, `Row`, `ColumnHeader`, `Cell`; row count, row index, column count, column index, selected state where the app set `selected`; the caption names the table.

- [ ] **Step 1:** Tests: `click_on_row_and_on_widget_in_it`, `enter_acts_on_focused_row`, `plain_row_is_no_tab_stop`, `last_row_has_no_line`, `header_row_keeps_its_line`, `hover_fades` (colour after half the recipe's duration lies between both ends), `roles_and_indexes` in `tests/accessibility.rs`, `disabled_ui` (widgets disabled, row not hovered).
- [ ] **Step 2:** They fail; implement; `TEST table`, `TEST accessibility` pass.
- [ ] **Step 3:** Snapshots with `common::snapshot_all`: `table` (demo with footer and caption), `table_states` (selected, hovered, expanded, checkbox column), `table_sideways`. Add the gallery card; regenerate the gallery PNGs.
- [ ] **Step 4:** Commit `feat: Table row states, roles and gallery card`.

## Step 2: long local lists

### Task 5: ScrollArea over a list

**Files:** Modify `src/components/scroll_area.rs`, `tests/tokens.rs` (exempt `scroll_area/list_tests.rs` by name: it holds tests only); create its tests as `#[cfg(test)]` module file `src/components/scroll_area/list_tests.rs`. Source to copy from: branch `spike/table-virtual-scroll`, commit 0865e24 (`show_list`, `Memory::lay_stretch`, its test file).

**Interfaces:** Produces, all `pub(crate)`:

```rust
struct List { count: u64, row_height: f32, shift: i64, scroll_to: Option<(u64, Option<Align>)>, nudge: f32, bar_right: Option<f32> }
struct Stretch { base: u64, rows: u64, offset: f32, height: f32, user_input: bool }
fn show_list<R>(self, ui: &mut Ui, list: List, add: impl FnOnce(&mut Ui, Stretch) -> R) -> ScrollAreaOutput<(R, Stretch)>;
```

Changes against the trial:
- `target_pending` returns `true` when the text has no `offset_target` field (the trial returns `false`). The `debug_assert!` stays.
- `nudge` moves the view by points in this pass (the glide of Task 7).
- `bar_right` puts the vertical bar at this x, for a list inside a wider sideways area.
- `user_input` is true when wheel, touch, fling, thumb or a scroll key moved the view since the last pass; `shift`, `nudge`, `scroll_to`, `scroll_to_me` and the focus scroll do not set it.
- `scroll_to` in a pass without a known viewport height is kept for the next pass.
- When `row_height` differs from the last pass, the position becomes the same row and the same share of it.
- `shift`, `scroll_to` and `nudge` count once per call; a caller in a repeated pass gives 0 and `None`.

- [ ] **Step 1:** Port the trial's 14 tests, with its measured limits as assertions (rows within 0.02 points; a pass across a move of the stretch differs by less than 0.01 points from a run without it). Add `unknown_state_text_counts_as_pending` (the parser takes a `&str`), `egui_state_text_is_known`, `scroll_to_in_the_first_pass`, `new_row_height_keeps_the_row`, `nudge_moves_by_points`, `disabled_ui_scrolls_the_list` (wheel, thumb, keys), `discarded_pass_shifts_once`, `trackpad_events_cross_a_move`, `bar_at_the_given_x`, `user_input_only_from_the_user`. The window size of the trial's helpers becomes a local constant.
- [ ] **Step 2:** They fail; implement; they pass.
- [ ] **Step 3:** `TEST scroll_area`: 43 passed, and `git status` shows no changed PNG.
- [ ] **Step 4:** Commit `feat: ScrollArea scrolls a list of any length (internal)`.

### Task 6: `rows`

**Files:** Create `table/list.rs`, `tests/table_list.rs`; modify `table.rs`, `table/columns.rs`, `examples/bench_frame.rs` (a table mode).

**Interfaces:** Consumes Task 5. Produces

```rust
impl Table { pub fn height(self, h: f32) -> Self; pub fn row_height(self, h: f32) -> Self;
                 pub fn scroll_to_row(self, index: usize, align: Option<Align>) -> Self; }
impl TableUi<'_> { pub fn rows<R>(&mut self, count: usize, add: impl FnMut(TableRow<'_>, usize) -> R); }
// list.rs, shared with Tasks 7 and 10:
pub(crate) struct Body { count: u64, shift: i64, scroll_to: Option<(u64, Option<Align>)>, glide_rows: u64, focus_row: Option<(Id, u64)> }
pub(crate) struct Shown { first: u64, offset: f32, drawn: Range<u64>, viewport_rows: f32, user_input: bool, focus: Option<Id> }
pub(crate) fn show_body(t: &mut TableUi<'_>, body: Body, key: impl FnMut(u64) -> Id, draw: impl FnMut(TableRow<'_>, u64)) -> Shown;
```

Decisions (the rest is design 3.3):
- One sideways area holds header, vertical area and footer, so Tab to a clipped head scrolls to it. The vertical bar stands at the visible right edge (`bar_right`).
- The body is a Tab stop whenever its rows overflow, also when they hold widgets.
- Drawn: visible rows plus one on each side, plus the focused row at its true place when that lies in the stretch, else clipped just outside the viewport edge on its side. The focused row is drawn in list order, so Tab from it goes to its neighbour.
- Release build without a finite height: the window's height, less nothing.

- [ ] **Step 1:** Tests: `draws_the_screen_plus_three_at_most` at 1'000'000 rows, at the top, in the middle, at the end; `last_row_is_in_place` (within 0.1 points); `shrinks_to_few_rows`; `header_and_footer_stay`; `sideways_scroll_moves_all_three_and_not_the_bar`; `auto_widths_only_grow_while_scrolling` and `..measured_again_after_theme_change`, `..after_a_change_of_columns`; `focus_survives_scrolling_away`; `tab_past_the_last_drawn_row` (50 Tabs through rows with a button each); `home_end_page_keys`; `wheel_goes_to_the_parent_at_the_ends`; `scroll_to_row_top_centre_bottom_nearest`; `taller_cell_panics_in_debug`; `two_windowed_bodies_panic_in_debug`; `no_height_panics_in_debug`; `height_setter`; `row_height_is_whole_pixels` (at 1.5 pixels per point); `row_mixed_with_rows_panics_in_debug`; `one_row_in_place_of_an_empty_list`; `row_info_has_the_true_index` (AccessKit); Review Focus: `list_shrinks_to_nothing_while_far_down_and_focused`, `style_and_scale_change_keep_the_first_row`, `tiny_areas` (sizes 0x0, 1x1, 200x20).
- [ ] **Step 2:** They fail; implement; `TEST table_list` passes. Snapshot `table_rows` (middle of a long list, bar shown).
- [ ] **Step 3:** Measure with `examples/bench_frame.rs`: 100 and 1'000'000 rows, same window; the frame times go into the commit message and differ by less than 10 %.
- [ ] **Step 4:** Commit `feat: Table::rows draws only the visible rows`.

### Task 7: `rows_by_key` and the glide

**Files:** Modify `table/list.rs`, `tests/table_list.rs`.

**Interfaces:** Produces

```rust
impl TableUi<'_> { pub fn rows_by_key<K: Clone + Eq + Hash + Send + Sync + 'static, R>(&mut self, count: usize,
    key: impl FnMut(usize) -> K, add: impl FnMut(TableRow<'_>, usize) -> R); }
pub(crate) fn find_shift<K: Eq>(drawn: &[(u64, K)], first: usize, count: u64, key: impl FnMut(u64) -> K, budget: usize) -> Option<i64>;
```

Decisions: a row's id is `table_id.with(hash)` with the key hashed to a `u64`, here and in Task 10, so `K` needs no `Debug`. `find_shift` as design 3.3 (outwards from the old index, then the next drawn key; 10'000 comparisons in all; `None` keeps the index). The glide (rule 9): starts when the table stands at row 0 with offset 0 before the change, no row has the focus and `shift > 0`; the view first keeps its rows, at most one screen away from the top (more is skipped at once), then `nudge` closes the distance in 0.5 s with ease-out; a further `shift` adds to the distance; `user_input` ends it; `animation_time == 0` skips it.

- [ ] **Step 1:** Unit tests of `find_shift`: insert above, delete above, first row gone, list replaced (`None` after 10'000 calls of `key`), unchanged list (one call). Widget tests: `inserts_above_do_not_move_the_view`, `deletes_above_do_not_move_the_view`, `changes_below_do_not_move_the_view`, `focus_stays_with_its_entry`, `glide_at_the_top` (monotonic, ends at 0 within 0.5 s, then no repaint), `glide_ends_on_wheel`, `no_glide_with_focus_in_a_row`, `reduced_motion`, `duplicate_keys_do_not_panic` (Review Focus; both rows show, their ids differ by a counter).
- [ ] **Step 2:** They fail; implement; `TEST table_list` passes.
- [ ] **Step 3:** Commit `feat: Table::rows_by_key keeps the view on its rows`.

## Step 3: remote rows

### Task 8: Store, part 1: windows and requests

**Files:** Create `table/store.rs`, `tests/table_store/main.rs`, `tests/table_store/server.rs`.

**Interfaces:** Produces the types of design 4.2, all fields public, and

```rust
impl<T, K: Clone + Eq + Hash> RemoteRows<T, K> {         // Default as new()
    pub fn new() -> Self; pub fn anchor_by_key(self, yes: bool) -> Self; pub fn page_size(self, rows: usize) -> Self;
    pub fn take_requests(&mut self) -> Vec<RowRequest<K>>;
    pub fn answer(&mut self, request: RequestId, window: RowWindow<T, K>) -> bool;
    pub fn fail(&mut self, request: RequestId, why: RowFailure);
    pub fn changed(&mut self, list: ListId, change: RowChange<T, K>);
    pub fn closed(&mut self, list: ListId, why: impl Into<String>);
    pub fn reset(&mut self); pub fn reopen(&mut self);
    pub fn scroll_to_first(&mut self); pub fn scroll_to_last(&mut self);
    pub fn scroll_to_index(&mut self, index: u64); pub fn scroll_to_key(&mut self, key: K);
    pub fn count(&self) -> Option<u64>; pub fn get(&self, index: u64) -> Option<(&K, &T)>;
    pub fn update<R>(&mut self, key: &K, edit: impl FnOnce(&mut T) -> R) -> Option<R>;
    pub fn is_loading(&self) -> bool; pub fn error(&self) -> Option<&str>; pub fn new_above(&self) -> u64;
}
impl<K> RowRequest<K> {
    pub fn offset(&self) -> Option<u64>;   // Index anchor: index - min(before, index); Key anchor: None
    pub fn limit(&self) -> Option<usize>;  // Index anchor: min(before, index) + 1 + after; Key anchor: None
}
impl<T, K> RowWindow<T, K> { pub fn from_offset(count: u64, offset: u64, rows: Vec<(K, T)>) -> Self; }
pub struct ListId(u64); pub struct RequestId(u64);          // Copy, Eq, Hash, Debug
#[doc(hidden)] pub struct RowsShown<K> { pub first: u64, pub offset: f32, pub drawn: Range<u64>, pub screen_rows: f32,
    pub user_input: bool, pub focus: Option<K> }
#[doc(hidden)] pub struct RowsFrame { pub count: Option<u64>, pub shift: i64, pub scroll_to: Option<u64>, pub glide_rows: u64,
    pub reset: bool /* the rows were dropped: measure again */, pub waiting: bool /* a request is under way or due */ }
impl<T, K> RemoteRows<T, K> {
    #[doc(hidden)] pub fn begin_frame(&mut self, now: f64) -> RowsFrame;   // hands shift, scroll_to, glide out once
    #[doc(hidden)] pub fn end_frame(&mut self, now: f64, shown: RowsShown<K>) -> Option<f64>; // seconds until it must run again
}
```

`scroll_to` puts the row at the top. `answer`, `fail`, `changed`, `closed` have no clock: what they start is timed at the next `begin_frame`. `begin_frame` and `end_frame` may run several times with the same `now`.

The fake server (`server.rs`): a `Vec<(K, T)>`, a queue of messages with delivery times, a seeded generator (xorshift, no dependency); it answers `Index` and `Key` anchors, and can insert, delete, delay, reorder, cut to 50 rows, drop and fail. A driver steps time by 1/60 s and plays the table: it applies `shift` and `scroll_to` to a simulated position.

- [ ] **Step 1:** Tests named after the rules, each with the rule's numbers: `rule1_holds_two_pages_and_the_screen`, `rule1_focused_row_is_kept`, `rule1_page_smaller_than_the_screen`, `is_loading`, `scroll_to_key_needs_key_anchors` (debug panic), `rule2_asks_at_a_quarter_page`, `rule2_one_request_at_a_time`, `rule3_quiet_while_fast_then_150_ms`, `rule4_short_answers_fill_the_screen_first`, `rule4_useless_answer_is_a_failure`, `rule4_answer_for_a_left_place_is_none`, `rule4_count_smaller_than_position`, `rule5_backoff_1_2_4_to_30`, `rule5_timeout_30_s`, `rule5_final_and_closed_stop`, `rule6_late_messages_do_nothing` (`answer` returns `false`), `rule14_empty_list`, `offset_and_limit` (also near the start of the list and with a key anchor), `from_offset`, `repeated_open_has_a_new_list_id`, `slow_scroll_over_1000_rows` (at most 16 requests), `fling_over_the_list` (at most 3), `duplicate_keys_from_the_server` (Review Focus: the later row stays, requests stop).
- [ ] **Step 2:** They fail; implement; `TEST table_store` passes. `grep -nE '(^|[^_a-z])egui::' src/components/table/store.rs` finds nothing.
- [ ] **Step 3:** Commit `feat: RemoteRows decides what to fetch`.

### Task 9: Store, part 2: changes

**Files:** Modify `table/store.rs`, `tests/table_store/`.

**Interfaces:** Consumes Task 8; no new names.

- [ ] **Step 1:** Tests: `rule7_reads_again_every_250_ms_at_most` (100 changes per second for 10 s: at most 41 requests), `rule7_content_updates_ask_nothing`, `rule7_change_during_a_request_is_laid_over`, `rule7_count_waits_for_the_answer`, `rule7_key_is_held_once`, `rule8_key_anchor_keeps_the_row` (10'000 rows inserted above), `rule8_index_anchor_up_to_100`, `rule8_row_gone_next_one_takes_over`, `rule8_100_deleted_above_near_the_end` (with the 50-row server), `rule9_new_rows_at_the_top`, `rule9_new_above_counts_away_from_the_top`, `rule10_reopen_keeps_reset_drops`, `scroll_to_first_last_index_key`, `scroll_to_key_not_found`, `update_by_key`, `focused_row_deleted_while_far_down` (Review Focus).
- [ ] **Step 2:** `random_server`: 50 seeds with key anchors and 50 with index anchors, 20 simulated seconds each; the driver jumps to the next event or wake while nothing moves; it then rests until no request is under way and no wake is due (at most 120 simulated seconds). After that the drawn rows equal the server's; between two frames the first visible key keeps its place unless the user, the glide or its deletion moved it (index anchors: checked only while at most 100 rows were inserted above between two answers); held rows stay within rule 1; the failing seed is printed. The test runs in under 30 s and under `MemoryMax=2G`.
- [ ] **Step 3:** They fail; implement; `TEST table_store` passes; run `random_server` once in release mode with 20'000 seeds (`TABLE_SEEDS=20000`) and put the result into the commit message.
- [ ] **Step 4:** Commit `feat: RemoteRows follows changes without a jump`.

### Task 10: `remote_rows`

**Files:** Create `table/remote.rs`, `tests/table_remote.rs`; modify `table.rs`.

**Interfaces:** Consumes `show_body` (Task 6), the glide (Task 7), the store. Produces

```rust
impl TableUi<'_> { pub fn remote_rows<T, K, R>(&mut self, rows: &mut RemoteRows<T, K>, add: impl FnMut(TableRow<'_>, RemoteRow<'_, T, K>) -> R); }
pub struct RemoteRow<'a, T, K> { pub index: u64, pub key: &'a K, /* row */ }   // Deref<Target = T>, #[non_exhaustive]
```

Decisions: a placeholder is one `skeleton` bar per visible column, as high as the text's line less a quarter, 3/4 of the column's width, in the column's alignment; all bars pulse in step from `ctx.input(time)`; they stand still as rule 12 says, and then ask for no repaint. Before the first answer the body fills its height with placeholders and shows no bar. AccessKit marks the table busy while placeholders show. `Table::scroll_to_row` with `remote_rows` fails a `debug_assert!`.

- [ ] **Step 1:** Tests: `first_answer_fills_the_screen`, `placeholders_then_rows`, `pulse_stops_after_final`, `idle_table_does_not_repaint`, `wakes_itself_for_a_retry`, `focus_stays_with_the_key`, `one_million_rows_end_to_end` (thumb to the end; drawn rows at most the screen plus three, held rows within rule 1, the last row within 0.1 points), `no_bar_before_the_first_answer`, `pulse_stands_still_under_reduced_motion`, `no_glide_with_focus_in_a_remote_row`, `widths_measured_again_after_reset`, `scroll_to_row_with_remote_rows_panics_in_debug`, `home_end_thumb`, `row_count_for_screen_readers`, `empty_list_shows_the_app_s_row`; Review Focus: `hidden_for_minutes_then_shown` (one request, no glide, same row), `tiny_remote_areas` (at most one request, none repeated).
- [ ] **Step 2:** They fail; implement; `TEST table_remote` passes. Snapshots `table_placeholders` (before the first answer; half loaded).
- [ ] **Step 3:** Commit `feat: Table::remote_rows`.

### Task 11: Remote demo and recipe

**Files:** Modify `examples/gallery/main.rs` (a "Remote table" page; a button at the top of the gallery switches between the components and it, and `#remote-table` in the browser's address opens it), `plugin/skills/build-ui/references/component-map.md`; create `plugin/skills/build-ui/references/remote-table.md` and link it from `plugin/skills/build-ui/SKILL.md`; modify `src/lib.rs` (`skill_docs`).

Decisions: the page simulates a server in the app, without threads (it also runs in the browser): latency 50 to 2000 ms, failure rate, live inserts per second, 1'000'000 rows, all set by controls; it shows the number of requests and `new_above`. The recipe shows an `offset`/`limit` endpoint and a server with list handles, both with a stub transport, and names the limits (repaint from the network thread, index anchors and 100 rows, a restart opens at the top).

- [ ] **Step 1:** Write page and recipe; `cargo test --doc -p shadcn-egui --jobs 4` compiles the recipe; the wasm clippy gate of `CLAUDE.md` passes.
- [ ] **Step 2:** Play fling, slow wheel and thumb drag at 50, 300 and 2000 ms through a test driver in `tests/table_remote.rs` and print requests and the time until rows show, for limits of 1, 2 and 4 screens per second and 80, 150 and 250 ms. Report the table; the controller picks the numbers of rule 3; design, constants and the tests of Task 8 change together.
- [ ] **Step 3:** Commit `docs: remote table demo and recipe`.

## Step 4: sort, filter, hidden and moved columns

### Task 12: Icons

**Files:** Modify `crates/shadcn-egui-core/src/icon.rs`, `tools/icongen/src/lib.rs` (`SLOT_NAMES`), `tools/icongen/scripts/generate-crates.sh`, `plugin/skills/port-component/references/upstream.md` (fixture command); regenerate all icon crates and fixtures.

**Interfaces:** Produces `IconSlots::{sort_none, sort_ascending, sort_descending, filter}`: lucide `arrow-up-down`, `arrow-up`, `arrow-down`, `list-filter`; the other libraries use their own icon for the same shape, taken from upstream's icon map where it has one.

- [ ] **Step 1:** Add the slots; run `generate-crates.sh <scratch dir>`; regenerate the fixtures.
- [ ] **Step 2:** The icongen gates of `CLAUDE.md` pass with `ICONGEN_DOWNLOADS` set; `TEST icon_sets` passes; look at the four icons in each set; `scripts/check-package-size.sh` passes.
- [ ] **Step 3:** Commit `feat: icons for sort and filter in every icon set`.

### Task 13: `TableView` and Tab order

**Files:** Create `table/view.rs`, `table/tab_order.rs`, `tests/table_view.rs`; modify `table.rs`, `table/row.rs`, `table/columns.rs`. Source to copy from: branch `spike/table-tab-order`, commit 1ebf062 (`RowTab`).

**Interfaces:** Produces

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct TableView;
impl TableView { pub fn new() -> Self; pub fn order(&self) -> &[String]; pub fn hidden(&self) -> &[String];
    pub fn set_order(&mut self, ids: impl IntoIterator<Item = impl Into<String>>); pub fn set_hidden(&mut self, id: &str, hidden: bool);
    pub fn is_hidden(&self, id: &str) -> bool;
    pub(crate) fn move_column(&mut self, columns: &[Column], id: &str, to: usize);
    pub(crate) fn screen_order(&self, columns: &[Column]) -> Vec<usize>; }
impl<'a> Table<'a> { pub fn view(self, view: &'a mut TableView) -> Self; }
impl Column { pub fn hideable(self, yes: bool) -> Self; pub fn movable(self, yes: bool) -> Self; }
```

Decisions: `screen_order` puts the known ids of `order` first in their order; a column missing there stands after its declared left neighbour; a `movable(false)` column keeps its declared place. `screen_order` is computed once at the start of `show`; a dropped head changes the view after the closure, for the next pass. The docs say that the closure cannot use the view it lent to the table. The row draws each cell at once at its screen place, in the declared call order. `tab_order` runs only when the screen order differs from the declared one, header and footer rows included; it names nothing after a trigger whose popup is open (`Popup::is_id_open` for the popup id of the widget's response).

- [ ] **Step 1:** Unit tests of `screen_order`: unknown ids, new column, `hideable(false)` hidden in an old view, `movable(false)`. Widget tests: `hidden_cells_do_not_run`, `row_code_does_not_change`, `widths_follow_the_id`, `span_over_moved_and_hidden_columns`, `missing_column_id_panics_in_debug`, `last_visible_column_and_row_fill`; the trial's 15 Tab tests against the real Table, plus `tab_inside_a_windowed_body` (Tab over 50 rows, moved columns), `tab_with_a_span`, `tab_enters_an_open_popover` (declared and moved order).
- [ ] **Step 2:** They fail; implement; `TEST table_view` passes. Snapshot `table_view` (one hidden, one moved column, footer with a span).
- [ ] **Step 3:** Commit `feat: TableView hides and moves columns`.

### Task 14: Heads with sort and filter

**Files:** Create `table/head.rs`; modify `table/row.rs`, `tests/table_view.rs`.

**Interfaces:** Produces

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub enum SortState { #[default] Unsorted, Ascending, Descending }
impl TableHead { pub fn new(text: impl Into<String>) -> Self; pub fn sort(self, state: SortState) -> Self;
    pub fn show(self, r: &mut TableRowUi<'_>) -> TableHeadOutput;
    pub fn show_filter<R>(self, r: &mut TableRowUi<'_>, active: bool, add: impl FnOnce(&mut Ui) -> R) -> TableHeadOutput<R>; }
#[non_exhaustive] pub struct TableHeadOutput<R = ()> { pub response: Option<Response>, pub inner: Option<R> /* while the filter is open */ }
impl<R> TableHeadOutput<R> { pub fn sort_clicked(&self) -> bool; }
```

Decisions: the sort button is `ButtonVariant::Ghost`, its text in line with a plain head's text (the guide's look), icon at the end. The filter button is an icon-only ghost button named "Filter <text>", in the `Secondary` variant while `active`; its popover is called only while open or on the opening click. AccessKit: sort direction on the column header.

- [ ] **Step 1:** Tests: `sort_click_enter_space`, `hidden_head_reports_nothing`, `sort_direction_for_screen_readers`, `filter_opens_and_closes` (Escape gives the focus back to its button), `filter_controls_work` (checkbox, input), `closed_filter_does_not_repaint`, `right_aligned_head`.
- [ ] **Step 2:** They fail; implement; `TEST table_view` passes. Snapshots `table_heads` (three sort states, active filter), `table_filter_open`.
- [ ] **Step 3:** Commit `feat: TableHead with sort and filter`.

### Task 15: Columns menu and dragging a head

**Files:** Modify `table/view.rs`, `table/head.rs`, `tests/table_view.rs`, `examples/gallery/main.rs`, `src/reference.rs`.

**Interfaces:** Produces `TableColumnsMenu::new(text: impl Into<String>, columns: &[Column], view: &mut TableView)` a leaf (`impl Widget`; `changed()` when the view changed).

Decisions: one row per column in screen order: a checkbox (hideable columns), the name, up and down icon buttons (movable columns; disabled at the ends and next to a fixed column). The popover stays open over a change, and the focus stays on the pressed button's column. The last visible column cannot be hidden. A head is dragged once egui counts the press as a drag and no longer as a click, so one gesture never moves and sorts; the line shows at the nearest gap between movable columns, in the primary role at the hairline's double width; Escape ends the drag without a change; near the sideways edge the table scrolls.

- [ ] **Step 1:** Tests: `menu_hides_and_shows`, `menu_moves_by_keyboard`, `last_column_stays`, `drag_moves_the_column`, `short_drag_sorts_long_drag_does_not`, `escape_cancels`, `fixed_column_is_no_target`, `drag_scrolls_sideways`.
- [ ] **Step 2:** They fail; implement; `TEST table_view` passes. Snapshots `table_columns_menu`, `table_drag`. The gallery's remote page gets sort, filter and columns menu; its server sorts and filters.
- [ ] **Step 3:** Commit `feat: columns menu and movable heads`.

## Finish

### Task 16: Docs and gates

**Files:** Modify `CHANGES.md`, `plugin/skills/build-ui/references/{component-map,gotchas}.md`, `plugin/skills/build-ui/SKILL.md`, `CLAUDE.md` where the layout changed.

- [ ] **Step 1:** `CHANGES.md` under New, each entry at most three sentences, for users: Table; long lists and remote rows; sort, filter, hidden and moved columns; `egui_extras` tables without stripes. Apps that write out every field of `IconSlots` cannot exist (`#[non_exhaustive]`), so no upgrade note is needed.
- [ ] **Step 2:** Table leaves "Not yet ported"; the limits of design 3.4, 4.3 rule 8 and section 5 are in the docs.
- [ ] **Step 3:** All gates of `CLAUDE.md`, the workspace tests through `cargo nextest`; exit code and test count of each in the report.
- [ ] **Step 4:** Commit `docs: Table in CHANGES and the skills`. A review of the whole branch follows; every finding is fixed on the branch. No push without the maintainer's word.
