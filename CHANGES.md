# Changelog

All notable changes to the `shadcn-egui` crates and the Claude Code plugin
are recorded here. The format is based on
[Keep a Changelog](https://keepachangelog.com), and the project aims to follow [Semantic Versioning](https://semver.org).

## [Unreleased]

### New

### Changed

### Fixed

## 0.13.0 - 2026-12-31

### New

- `Table` draws shadcn's table: a header, rows, a footer and a caption in columns that fit their content, have a fixed width or take the room that is left. A row can be selected, expanded or clicked, with the mouse or the keyboard. A table wider than its room scrolls sideways.
- A `Table` shows long lists: `rows` draws only the rows in view, so a million rows scroll as smoothly as a hundred, while the header and the footer stay in place. With `rows_by_key` the view and the focus keep their place in a list that changes above them, such as a live log, and new entries at the top glide in. All rows of such a list have the same height (`Table::row_height`).
- A `Table` shows lists that live on a server, with `remote_rows` and a `RemoteRows` store: it loads the rows near the view, tries again after a failure and keeps the view in place when the list changes. The app sends the requests with its own network code. The `build-ui` skill has examples for an `offset`/`limit` endpoint and for a server that reports changes.
- A `TableHead` gives a column a button to sort by it, one that opens a filter, or both. The app orders and filters its rows. A filter cannot hold a `Select`.
- The user can hide and move the columns of a `Table` that has a `TableView`: in the list of a `TableColumnsMenu` button, or by dragging a head with the mouse. An app can save the order and the hidden columns and set them again.
- `Theme::icons` has four new slots for the sort and filter buttons of a `TableHead`: `sort_none`, `sort_ascending`, `sort_descending` and `filter`. Every icon library fills them. An app's own icon set built from `IconSlots::all(icon)` shows `icon` in these slots until it sets them.
- The component gallery (the example, the browser gallery and `reference::gallery_ui`) has a sidebar from 768 points of width on: a click on a section's name scrolls the page to its card, until the user scrolls or moves the focus. The cards stand in the order of the sidebar, in one column where two have no room. The preset bar scrolls away with the page in a narrower window, and where it would fill more than half of the height.
- An app that shows the gallery can add sections of its own below the components, under a heading of its own in the sidebar, with `reference::gallery_ui_with` and `GallerySection`.
- The gallery example ends with the section "Remote table", a table over a million rows of a simulated slow server, which sorts and filters them; its columns can be hidden and moved. The Table's card, also in `reference::gallery_ui`, sorts by the amount, filters by the status and has a "Columns" menu to hide and move columns. `#remote-table` at the end of the browser gallery's address goes straight to it.

### Changed

- Tables built with `egui_extras` now look like shadcn's Table: no stripes, a line under the header and between the rows, shadcn's hover and selected row colours and wider cell padding. The hover colour shows only in a table with `TableBuilder::sense(Sense::click())`, and `egui_extras` still draws the text of a selected row in the focus ring colour.

### Fixed

- On a touch screen, a page did not scroll when the finger moved up or down on a `ScrollArea` that scrolls sideways, such as a wide table, and a sideways page did not scroll from an area that scrolls up and down. The page now scrolls and keeps moving after a fling, also when an area in between has nothing to scroll, unless both that area and the page are an `egui::ScrollArea`. A slanted swipe now moves either the page or the area, not both: the page if the finger starts out mostly in its direction and it can still move that way, otherwise the area.
- On a touch screen, scrolling or pinching a page with a finger that went down on a button, tab, checkbox, switch, select, clickable item or link badge gave that control the keyboard focus, and a tab was also selected. Now only a tap does that, as in a browser, and scrolling leaves the focus where it was. A mouse press still focuses at once, and a slider also takes the focus as soon as a finger touches it.
- The lines of a `layout::wrap_row` were too close together, at any gap, where cards or `layout::vstack`s start them: 12 points apart instead of 24, for example. They are now the full gap apart, also in egui's `horizontal_wrapped`, so such a layout can get a little higher.
- An app that calls egui's `request_discard` in every frame drew at the full frame rate for ever where it showed a `layout::vstack` in a `layout::row`. It now sleeps when nothing changes, unless the stack holds a widget that takes the full width, such as a Progress.
- An `AvatarGroup` at the end of a `layout::wrap_row` line ran past the edge, also inside a `layout::vstack`. It now goes to the next line as a whole and is centred on it, as in a browser.
- A `layout::wrap_row` of several lines beside a higher item in a `layout::row` or another `wrap_row` hung below the middle. It is now centred with all its lines, and a `wrap_row` of `layout::vstack`s inside another `wrap_row` no longer uses twice the drawing time.
- A `layout::vstack` or a Card in a `layout::wrap_row` that was once wider than the row stayed alone on its line when its content got smaller. It now goes back beside the item before it.
- A `layout::vstack` that fits its `layout::row` kept the app redrawing for ever where it held a `layout::wrap_row` with a full-width widget, such as a Progress, between other items. It now rests. In a row beside such a widget, the `wrap_row` of a stack can now break into two lines where it had one.
- In a ScrollArea, Tab to a control that already filled the visible part from edge to edge moved the view to the middle of that control, so its beginning could go out of sight. The view now stays where it is in a direction the control already fills.
- A Popover near the left or right side of the window covered its own button where it had no room below. It now opens above the button there, as it did in the middle of the window. Where it fits neither below nor above, it takes the side with more room.
- A screen reader now tells of the button of a Popover and of a Select that it opens something and whether that is open. An open Popover, Dialog, Tooltip or Select list now has a place on the screen for assistive technology.
- The list of a Select with many options was never higher than 400 points, however high the window. It now takes the room below or above the Select, whichever is larger, and scrolls only where that is too little.
- An app that showed new rows for hours, such as a log, kept growing in memory: by 1.5 to 2 kB for each new Button, Badge, Checkbox, Switch, Slider, Select, Progress, Kbd or Item, about 4 kB for Tabs, and less for an Alert, Avatar, Card or Separator. These now leave almost nothing behind once they are gone. An Input, Textarea or Field with one still leaves the small state that egui keeps for every text field.
- In a narrow window the demos of Progress, Avatar and Scroll Area in the component gallery were cut at the edge of their card; they now fit. A control in a card keeps the focus when a resize changes the number of card columns.

## 0.12.0 - 2026-12-25

### New

- An app can give a control the focus without moving the page: `scroll_area::focus_without_scroll(&response)`, as `focus({ preventScroll: true })` in a browser. Until now a ScrollArea jumped to a partly hidden button when a popover closed by Escape or Return and the app gave the focus back to that button. Focus from Tab or `request_focus` still scrolls the control into view (#74).

### Fixed

- After a click on an option of a Select, nothing had the focus: the arrow keys did nothing and Tab started at the first control of the window. The Select now has the focus again, also after a choice with Enter or Space that follows a click on the edge or the scroll bar of its list. A partly hidden Select does not scroll then, and a control that the app gives the focus on the change keeps it (#73).
- In a window that was closed and opened again, Tab to a partly hidden control in a ScrollArea could leave it hidden, while the window drew at the full frame rate. The control now comes into view, as when the window opened for the first time.

## 0.11.1 - 2026-12-24

### Changed

- The browser gallery now runs on egui 0.38.1.

## 0.11.0 - 2026-12-24

### New

- Icons can draw their horizontal and vertical lines sharp at small sizes, where the bars of a menu icon at 16 px are spread over two gray rows of pixels: set `icon_snap` in the theme's `Metrics` for all icons, or `IconView::snap(true)` for one. It is off by default and icons then look as before; when on, lines move by up to half a pixel and strokes become a whole number of pixels wide. An app that writes out every field of `Metrics` has to add the new one (#68).

### Fixed

- The window no longer stands still for seconds, using a gigabyte of memory or more, while a shadow fades in or out, as on a button that changes between the `Outline` and `Default` variants. It happened when a frame fell into the first or last few milliseconds of the fade (#65).
- An app with a closed Popover or a Tooltip that does not show now sleeps while nothing changes; it drew at the full frame rate all the time (#66).
- A click on a control that is partly hidden at the edge of a ScrollArea no longer scrolls it to the middle, away from the pointer, so the second click of a quick pair hits the same control. Tab, and a click on another control that moves the focus, still scroll the focused control into view (#67).
- In a ScrollArea inside another one, Tab to a partly hidden control brings it fully into view; both areas scrolled by the whole distance, which could push the control out at the other edge.
- An icon placed in a button's text with a colour of its own (`IconAtom` with `tint`) now follows a change of the theme's `icon_stroke` while the app runs; it kept the old stroke width.

## 0.10.1 - 2026-12-08

### Fixed

- At a display scale such as 125 %, a Switch's knob now sits in the middle of its track from top to bottom: the gaps above and below it differ by one pixel at most, where the knob could sit 3 px below the top of the track and 1 px above the bottom. At 100 % some Switches show their knob one pixel lower than before, in the place a browser draws it (#58).

## 0.10.0 - 2026-12-07

### Changed

- shadcn-egui now builds on egui 0.38: an app moves its egui, eframe, egui-winit, egui_extras and egui_kittest dependencies to 0.38 with it.
- Code text an app writes with egui's `RichText::code` now looks like shadcn's inline code, from the style's new `typography_inline_code` recipe: a muted background with 4 px rounded corners and a little space on each side, in the theme's text colour; it had egui's own grey background in every theme. The text keeps the theme's monospace size (13 px) and regular weight, where shadcn's inline code is 14 px and semibold: egui code text has no size or weight of its own.
- build-ui skill: it names egui 0.38 for the app's egui, egui_kittest, egui_extras and egui-winit dependencies, where it named 0.37.

### Fixed

- Text the crate lays out (labels, titles, descriptions, `TextLook::layout`) now keeps the hanging indent an app sets with egui's `LayoutSection::wrap_indent`: the rows a paragraph wraps onto start at the indent and wrap to fit the width with it, as in an egui label. The indent was ignored, so the wrapped rows of a list item started under its bullet. Such a paragraph breaks its lines as plain wrapped text even where the look asks for balanced or pretty wrapping.

## 0.9.0 - 2026-12-07

### New

- Input and Textarea take `.monospace(true)`, shadcn's `font-mono` class: the typed text, the placeholder and the line height use the monospace font at the field's text size, so base64 keys and aligned columns of a config file are easy to read and check. Setting a monospace font through egui's `override_font_id` has no effect on these fields (#54).

### Fixed

- At a display scale such as 125 % or 150 %, a Switch's knob now sits the same whole number of pixels from the end of its track whether it is off or on; it could sit one or two pixels closer to one end than to the other. The knob also sits on whole pixels while it slides and is drawn sharp, one pixel higher in some styles where the track is not a whole number of pixels high (#50).
- In a horizontal Field, a Select after the label is now as wide as its options, and the label takes the rest of the row; it came out about 42 px wide in a 400 px card, its value running past the trigger and the card. A Slider after the label now shares the row with it as a text field does and takes most of it, where it came out about 12 px wide; inside a choice card, a Slider reached with Tab now rings the card, and a disabled one keeps the card from lighting up under the pointer (#39).

## 0.8.0 - 2026-11-05
### New
- Field lays out a form control with its label, description and errors: `Field::new().label("Email").description(..).error("Required.").show(ui, |ui| ui.add(Input::new(&mut email)))`, in a row with `.horizontal()` or `.responsive(true)`, grouped with `FieldSet` (legend, description) and `FieldGroup`, and divided by `FieldSeparator`; text fields in a horizontal field shrink to leave room for what follows them; `FieldLabel::choice_card()` turns a whole field into a card that toggles its checkbox or switch. An invalid field or one with an error turns its label, its control's border and the typed value red, and a press on a field's label, `field_label` or a plain `Label`, toggles, focuses or clicks its control, which it names for screen readers; a label after a disabled checkbox or switch looks faded and shows the not-allowed cursor. App variants style the parts of a field by the shadcn attributes the new state flags are named after: `State::HAS_CHECKED`, `HAS_FIELD`, `HAS_FOCUS_VISIBLE` and `HAS_DISABLED` for a choice card, `VARIANT_LABEL` and `VARIANT_LEGEND` for a legend, `AFTER_LEGEND`, `NTH_LAST_2`, `IN_FIELD_GROUP`, `IN_FIELD_LABEL`, `HAS_FIELD_CONTENT` and `HAS_HORIZONTAL`. (#27)
- Spinner shows the icon library's loader icon turning once a second, in the colour of the text around it: `spinner(ui)`, or `ui.add(Spinner::new())` with `.size(..)`, `.color(..)` and `.alt_text(..)` for the name screen readers hear ("Loading" by default). It stands still when egui's `animation_time` is 0, the crate's reduced motion setting, and asks for no redraw while hidden (#26).
- Avatar shows a round picture with initials while it loads or when it fails: `ui.add(Avatar::new("CN").image("https://…/me.png").alt_text("@me"))`, `Avatar::icon_only(icon, name)` for an icon instead of initials, `.size(AvatarSize::Sm)` or `Lg`, and `.badge(AvatarBadge::new())` for the status dot, with an icon by `.icon(..)`. `AvatarGroup::new().show(ui, |ui| ..)` overlaps avatars in a row, and `avatar_group_count(ui, "+3")` ends it in the size of the group's avatars. The image is a uri an installed egui image loader reads, or encoded bytes; a texture is not accepted, as the avatar's thin inner border is blended with the picture's pixels as on the shadcn page (#30).
- Item shows a row of media, a title with a description and actions at its end, as shadcn's list and settings rows: `Item::new().icon(lucide::INBOX).title("Inbox").description("3 new").show(ui, |ui| ui.add(Button::new("Open")))`, with `.image(..)` or `.media(|ui| ..)` (an avatar) for other media, `.variant(ItemVariant::Outline)` or `Muted`, `.size(ItemSize::Sm)` or `Xs`, and `item_header` and `item_footer` for a row above or below. `.link(true)` makes the whole row a link with the style's hover colour, and `.sense(Sense::click())` a button, both reached with Tab and shown with a focus ring. `ItemGroup::new().show(ui, |ui| ..)` stacks items with the gap of their size, and `item_separator(ui)` draws a line between two of them; app variants style the parts of an item by the shadcn attributes the new state flags are named after: `State::LINK` for a link item, `SIZE_XS` for an extra-small item, `HAS_SIZE_XS` for a group that holds an extra-small item, and `HAS_DESCRIPTION` for an item with a description (#29).
- `Badge::new("Docs").link(true)` makes a badge a link, as shadcn's `href` badge: it takes the style's hover colour, shows the pointing hand, takes keyboard focus with a ring and reports `clicked()` on a click or Enter (Space does nothing, as on a web link). Screen readers announce it as a link, and its text does not select with the mouse. Open the target in your `clicked()` branch, for example with `ctx.open_url` (#29).
- Scroll Area: `ScrollArea::vertical().show(ui, |ui| ..)`, or `horizontal()` and `both()`, scrolls its content behind shadcn's thin bars with the `border`-coloured thumb, shown while the pointer is over the area and hidden 600 ms after it leaves; it takes egui's setters (`.max_height(..)`, `.auto_shrink(..)`, `.id_salt(..)`, …) and `.show_rows(..)`. This fixes the scroll bar thumb that turned bright `accent` on hover: a plain `egui::ScrollArea` keeps egui's bars and colours by design, so use the crate's where shadcn scrolls. An area that overflows and has nothing to focus inside is a Tab stop with a focus ring and scrolls by the arrow keys, Page Up/Down, Space, Home and End, also in a disabled area, where the wheel, the thumb and a touch drag scroll it too and the widgets inside stay disabled (#28).
- The gallery (`cargo run --example gallery --features fonts-all,icons-all`) now runs on a machine without a usable GPU: it prints "gallery: drawing on the CPU, as wgpu did not start: <the cause wgpu gave>" and draws the same picture on the CPU, also where wgpu finds only a software adapter such as llvmpipe, which costs many times the CPU time (set `SHADCN_EGUI_SOFTWARE_GPU=1` to use it anyway). Add `-- --cpu` to draw on the CPU on purpose; on either path, warnings such as a preset value this build cannot show print on stderr. The build-ui skill's guide to CPU rendering points at this renderer, and its advice on matching the GPU's pixels, on redrawing only what changed, on falling back from eframe and on `egui-winit`'s clipboard feature is updated.

### Changed
- shadcn-egui now builds on egui 0.37: an app moves its egui, eframe, egui-winit and egui_kittest dependencies to 0.37 with it. The `id_salt(..)` setters of Input, Textarea, Field, the choice card, Alert, AvatarGroup, Item, ItemGroup and ScrollArea, and the id of `Dialog::new`, now take a value that implements `Debug` as well as `Hash`, as egui's own `id_salt` does; strings, numbers and tuples of them work as before.
- After a scroll by the arrow keys, Page Up/Down, Space, Home, End or a drag on a scroll bar, the `state` of the crate ScrollArea's output shows the new offset one frame later than before: in the frame that draws the content at that offset.
- Dialog, Popover, the Select list and Tooltip now open as on the shadcn page: they fade in from 95 % of their size within 100 ms (the tooltip within 150 ms), a popover, list or tooltip sliding in 8 px from its trigger's side, and the dialog's backdrop fades in with the panel; under egui 0.37 alone they would fade in over 0.2 s, without zoom or slide. With egui's `animation_time` at 0 they appear at once. While they open, a click lands where they are drawn; when they close, they still disappear at once.
- A touch drag or a trackpad scroll past the end of a crate ScrollArea now stops at the edge, as the browser's scroll area does, and a touch fling in a disabled area slows down as egui 0.37's own fling does.
- build-ui skill: it names egui 0.37 and egui_kittest 0.37, and egui's `Panel::left`, `right`, `top` and `bottom` where it named `SidePanel` and `TopBottomPanel`. It says that a snapshot test now fails on a button, input or other control without an accessible name, and how to name it.
- Button, Checkbox, Input, Label, Select, Slider, Switch and Tabs no longer have `.enabled(..)`: write `ui.add_enabled(false, Button::new("Save"))` where you wrote `ui.add(Button::new("Save").enabled(false))`, or disable a whole area with `ui.add_enabled_ui(false, |ui| ..)` or `ui.disable()`. A disabled widget now shows no hover tooltip, neither egui's `on_hover_text` nor the crate's `Tooltip`, as a disabled control in the browser takes no pointer; give it a hint with `.on_disabled_hover_text(..)`. Its look stays the same, and `ui.add_enabled(false, Label::new(..))` draws the faded label of a disabled control.
- Separator, Slider and Tabs take the crate-wide `shadcn_egui::Orientation` in `.orientation(..)`; `SeparatorOrientation`, `SliderOrientation` and `TabsOrientation` are gone, so replace each with `Orientation`, or write `.vertical()` on a Separator or Slider. A vertical separator is now `ui.add(Separator::new().vertical())`, which replaces `separator_vertical(ui)`. (#27)
- `label::description` is gone. Inside a Field, give the text with `.description(..)` or `field_description(ui, text)`; elsewhere draw your own muted text, for example `TextLook::resolve(ui, &[&recipe], state).label(ui, text, TextWrapMode::Wrap)` with a recipe of `text-sm` in the muted foreground colour. That text is 14 px in every style, as on the shadcn pages; in lyra and mira `label::description` drew 12 px. (#27)
- `layout::form_row` is gone: replace `layout::form_row(ui, w, "Name", |ui| ..)` with `Field::new().horizontal().label("Name").show(ui, |ui| ..)`. The label then takes the room the control leaves instead of a fixed column, and the row stays as high as the label's line or the control. (#27)
- `layout::card(ui, |ui| ..)` is gone; `Card::new().show(ui, |ui| ..)` draws the same card. (#27)
- shadcn-egui no longer depends on `egui_extras`, so an app that does not use it builds one crate fewer. An app that uses `StripBuilder` or egui's image loaders keeps `egui_extras` in its own Cargo.toml. (#27)
- A `Label`, the text typed into an Input or Textarea and a Select's value now take the text colour of the `Ui` around it instead of the foreground colour, as shadcn sets no colour of its own there: under `override_text_color`, also outside a Field, or inside an invalid Field they follow that colour. With the theme's own text colour they look as before. (#27)
- The settings screen and the gallery (`reference::settings_ui`, `gallery_ui`) lay out their labelled controls as Fields: labels sit the style's field gap above their controls, selects fill their row, and each preset picker shows its help as the field's description. (#27)
- Button and Badge `.icon(..)` and `.icon_end(..)` now take the icon itself: write `.icon(lucide::MIC)` where you wrote `.icon(&lucide::MIC)`. They also take `Glyph::Spinner`, which shows a turning spinner in the icon's place, as in shadcn's `<Spinner data-icon="inline-start" />` (#26).
- `Theme::icons` has a new `loader` slot, the icon the spinner turns: each icon library supplies upstream's loader icon. An app's own icon set built from `IconSlots::all(icon)` shows `icon` as its spinner until it sets `s.loader` (#26).
- build-ui skill: the guide for apps that run their own egui frame loop now says to run each frame with `Context::run_ui` instead of `begin_pass`/`end_pass`. In such a loop, a drag over dialog, card or alert text left a selection that kept following the pointer after the button came up, and Ctrl+C copied nothing. The guide also shows how to pass copied text to your own clipboard when `egui-winit` runs without its clipboard features, and says what `is_pointer_over_egui()` reports under a `CentralPanel`.

### Fixed
- A horizontal Field whose label takes the room left, with a `Label` after it, such as a checkbox row, no longer flickers: the labels after it wrapped onto two lines in every other frame and the app redrew without pause.
- A letter with a combining accent typed as two characters, such as "e" followed by U+0301, is now drawn in crate text and input fields as one letter with its accent placed by the font, as in the browser. A word too long for a line of a Textarea no longer breaks between a letter and such an accent, which then went missing; this happened with accents outside the common Latin block, such as U+20DD or the Japanese voicing marks.
- Screen readers now announce a Switch as a switch, "on" or "off"; it was announced as a checkbox. The open Select list is announced as a list box whose options are "selected" or not, as on the shadcn page; before, each option was a button that was "pressed" or "not pressed". A Card is no longer announced as a pane, as the shadcn card is a plain box.
- Screen readers now name the checkbox or switch in a choice card by the card's text, for example "Share Across devices."; before, it had no name when the card's field had a title and no label.
- A Popover now opens centred under its trigger, as on the shadcn page, and above it when the window has no room below; before, it lined up with the trigger's left edge.
- A dialog, popover, select list or tooltip no longer shows its empty box for one frame away from its place, often at the top of the window, as it opens. In 0.7.0 this happened each time one of them opened.
- The first frame that shows a dialog, popover, select list, card or other box with a shadow no longer pauses the app while the shadow is built, and a box that grows, shrinks or fades no longer rebuilds its shadow every frame: each shadow is now built once and shared by every box that has it. Thin rings round a rounded corner, such as a card's outline in the luma and rhea styles, now draw as a smooth curve instead of a staircase, and large soft shadows lose their faint bands. (#25)
- Tabs with `.orientation(Orientation::Vertical)` now show their tabs in a column with the labels at the left, move between them with the Up and Down arrow keys, and draw the line variant's bar on the right; before, a vertical tab list looked and behaved like a horizontal one. Put the content beside it with `layout::row_top(ui, Tabs::content_gap(ui), |ui| ..)`, a new row that keeps its items at the top; a content box as high as the list reads `layout::stretch_height(ui)`. In any tab list, the arrow keys across the list (Left and Right in a vertical one, Up and Down in a horizontal one) now do nothing; before, they moved the focus out of the list to a neighbouring widget. (#27)
- Screen readers now announce every tab list as a tab list with its orientation, and each tab as a tab, "selected" on the active one, inside its list; before, a tab was announced as a selectable label that was "pressed" or "not pressed", outside the list. (#27)
- The open Select list's scroll bar is now shadcn's thin bar with the `border`-coloured thumb; it was egui's bar, whose thumb turned `accent` on hover (#28).
- An icon drawn with `IconView` now takes the colour of the text around it, as on the shadcn page: in a `Ui` that sets its own text colour, such as muted helper text, the icon was drawn in the foreground colour instead. `.color(..)` still sets a colour of its own, and now also takes a value that converts to a colour (#26).
- After a switch between light and dark mode, the text of every crate widget showed wrong glyphs (pieces of other letters) or no glyphs at all, and kept them until the text changed; only text typed into input fields was spared. Text now draws as in an app started in the new mode. The same happened whenever egui rebuilt its font atlas for another reason, such as an atlas almost full of glyphs.
- A widget with a shadow (a selected tab, a card, a dialog, a popover) no longer stalls the app each time it moves, fades in or out, or comes back after a frame without it: the shadow is built once per size and reused, where before every such frame built it again (about 100 ms in a debug build). The first frame that shows a shadow, and each frame of a shadow that changes size or grows in as a tab is selected, still build it, now in half the time (a tab bar's first frame in a debug build: 115 ms before, 51 ms now). (#25)
- Text you pass to a crate widget as an egui `LayoutJob` with a row limit (`job.wrap.max_rows`) now stops after that many rows and ends with its overflow character, as in an egui `Label`; before, the widget showed every row. The job's `break_anywhere` and `overflow_character` are kept as well. (#29)
- Badge text can now be selected with the mouse and copied with Ctrl+C, as on the shadcn page; before, a drag over a badge selected nothing. Setting egui's `selectable_labels` to false turns selection off for badges as for all other crate text; the build-ui skill now names this switch.
- Screen readers no longer announce a Label, Badge, Kbd, Card, Alert, Progress bar, `IconView` icon or the text of a crate widget as disabled when it sits in a disabled area (`ui.add_enabled_ui(false, ..)`, `ui.disable()`), as a browser does not for these elements; buttons, inputs and the other controls there are still announced as disabled. A label in such an area still looks faded.
- Screen readers no longer announce an app's own widget as disabled in a disabled area when it is given the role alert, alert dialog, navigation, status or another role that has no disabled state in the browser through `widget_info_with_role`. A widget given a role that has one, such as group, is still announced as disabled there.
- Icons now have exact edges: each edge pixel is as dark as the share of it the icon covers, in filled icons (Phosphor, Remix Icon, Hugeicons), in the filled parts of Lucide and Tabler icons and in the strokes of outline icons. Before, thin parts and slanted edges came out too heavy or too light, by up to a third of the full colour, and some filled icons showed a grey hairline where two of their shapes meet. Where two strokes meet or run close, as in the inside corner of a bend or where the arms of an X cross, the pixels between them came out too light, so lines looked thin or faded there.
- The curved edges of icons now follow the curve: the strokes of outline icons (circles, arcs, the loader, the heart) could sit up to a tenth of a pixel off it, and the outlines of filled icons (Phosphor, Remix Icon, Hugeicons) up to a fifth of a pixel at 256 px. Curves showed faint flat facets, and edge pixels up to a fifth too light or too dark. The icon data an app builds in grows with the extra precision: Phosphor from 3.3 to 12.3 MB, Remix Icon from 4.4 to 15.7 MB, Hugeicons from 1.9 to 2.5 MB.
- Hugeicons icons now draw their line ends and corners as the set designs them: flat or square ends where a line stops, and pointed or cut-off corners where it turns, in 2820 of the set's 6067 icons, such as `book-open-02`, `folder-library` and `notification-02`. Before, every Hugeicons line had round ends and round corners, so these icons looked softer than on the Hugeicons site and their flat-ended lines reached half a line width too far. Lucide and Tabler icons, which are round throughout, look as before.
- In an app with several windows (egui viewports), a `Theme::apply` in one window now redraws the other windows at once; before, they kept the old fonts, and after the first apply also the old colours, until their next input. A font change in the main window followed by a window that opens in the same frame no longer leaves the main window showing the old fonts until its next input. A `Theme::apply` of other colours in the middle of a frame no longer leaves the widgets drawn before it in the old colours until the next input, in any window, and a window open during the first apply no longer draws its headings in the body font for that frame.
- An app that applies two themes with different fonts in every frame, side by side in one window or one in the main window and one in another window, no longer redraws without pause while nothing changes; before, it loaded its fonts again in every frame. The fonts belong to the whole app, so all its windows now show the fonts of the latest change, such as a window that opens in fonts of its own, and the main window's fonts come back when that window closes.
- An app that switches between light and dark mode in every frame, such as a window kept in light mode beside a dark main window, or a light and a dark preview side by side, no longer redraws without pause while nothing changes; before, it drew every frame again and asked for the next one at once. A window kept in another mode than the main window also no longer makes the app prepare its fonts and all its text again in every frame. Such a window now draws its text in the main window's text weight: dark text in a light window beside a dark main window comes out a little bolder, light text in a dark window beside a light main window a little fainter.
- In an app with several windows (egui viewports), each window now shows focus rings on its own, as each browser tab does: a mouse click in one window no longer removes the ring that the keyboard put on a widget in another window. Before, a widget that a click focused in a second window could also show a ring, because the second window took the keyboard use of the main window as its own.
- In an app with windows on two monitors of different scale (100 % and 150 %), stroke widths that the app sets itself in egui's style now stay; before, the theme set its own line width again in every frame. The style holds one line width for all windows, so after a scale change the plain egui widgets of the other window draw lines of that width.
- In an app with several windows (egui viewports), Space held on a button in each of two windows at the same time now clicks each button when Space comes up in its own window. Before, only the button that Space went down on last clicked; the other one lost its pressed look while Space was still down and did nothing when Space came up.
- In an app with several windows (egui viewports) that draw the same widgets, such as one panel shown in two windows, a widget no longer shows in one window the colour or size it has in the other, such as the hovered look of a button the pointer is over in the other window; each window now shows its own, with its own transitions.
- In an app with several windows (egui viewports), the text of crate widgets was laid out again in every frame that redrew two windows, the shadows of cards, dialogs, popovers and selected tabs were built again, and so were faded boxes with a missing border side, such as a button group fading in, which cost CPU time; a second window with no crate text in it, or one on a monitor of another scale (150 % beside 100 %), did the same to the text of the main window. Each window now reuses what it drew in its last frame, and the stored text and shapes of a closed window are freed.

## 0.7.0 - 2026-10-29
### New
- `ui.add(Progress::new(0.4))` draws a shadcn progress bar, or `Progress::from_value(value, max)` with shadcn's `value` and `max`; `progress(ui, fraction)` is the shortcut. It fills its column at the style's height, takes `.desired_width(..)` and `.variant(..)`, and a new value slides to its place over 150 ms as on the shadcn page.
- `ui.add(Textarea::new(&mut text))` draws shadcn's multi-line text field, also as `textarea(ui, &mut text)`, with `.hint_text(..)` for the placeholder, `.invalid(..)`, `.desired_width(..)` and `.variant(..)`; `.show(ui)` returns egui's `TextEditOutput`. It grows with its text from the style's minimum height and shows no resize handle; Enter starts a new line and Tab moves on to the next field, as in the browser.
- Alert: `ui.add(Alert::new().icon(..).title(..).description(..))` shows shadcn's alert, with `.variant(AlertVariant::Destructive)`, and `Alert::new().show(ui, |ui| ..)` takes content of its own, with `alert_title`, `alert_description` and `alert_action` (a button or other widgets in the alert's top right corner); your own widgets in the closure take the description's place and look (muted text, stacked with no gap) and come before `alert_action`. Screen readers announce it as an alert.
- Kbd shows a key as a chip: `kbd(ui, "Ctrl")`, or `Kbd::new(..)` with text and icons and `Kbd::icon_only(icon, name)` for an icon alone. `KbdGroup::new().show(ui, |ui| ..)` sets the chips of one shortcut and the text between them in one row.
- Every component takes app variants, and Button, Card, Switch and Select also app sizes: `const DANGER: AppVariant<ButtonVariant> = ButtonVariant::app("danger");` names one, `Theme::vega().variant(DANGER, ButtonVariant::Ghost, |r, _style| r.button.text.set(Paint::Role(Role::Destructive, 1.0)))` defines it on the theme from a built-in variant (`Theme::size` for a size), and `Button::new("Delete").variant(DANGER)` draws it. The edit gets one recipe per part of the component (`ButtonRecipes`, `CardRecipes`, `TabsRecipes`, …), changes values with `prop.set(..)`, `prop.on(state, ..)` and `recipe.recolor(from, to)`, and keeps everything else of the base in every style, state and mode; card, dialog and popover parts take their parent's variant. Components that had no variant now have one with only `Default` and a `.variant(..)` setter: `CheckboxVariant`, `InputVariant`, `LabelVariant`, `SeparatorVariant`, `SwitchVariant`, `SelectVariant`, `SliderVariant`, `CardVariant`, `DialogVariant`, `PopoverVariant` and `TooltipVariant`.
- App colours give app variants a colour no palette role has: `Theme::color(BRAND, light, dark)` defines one for both modes, with `const BRAND: Role = Role::custom("brand");`. A name the theme does not define, as variant or as colour, stops a debug build with an assertion; in a release build an undefined variant draws as `Default`, and a variant's change to an undefined colour is left out, so that part keeps its base variant's colour; `Theme::role` gives the foreground colour for it.
- `Tooltip::new(&resp).show(ui, |ui| ..)` shows any content in a tooltip, with `.variant(..)` for an app variant; it opens as `tooltip(resp, text)` does, which stays as the shortcut for a text.
- `ui.add(Separator::new())` draws a separator, with `.orientation(SeparatorOrientation::Vertical)` and `.variant(..)`; `separator(ui)` and `separator_vertical(ui)` stay as shortcuts.
- Text a style marks `text-balance` or `text-pretty` breaks its lines where Chrome does: balanced text of up to six lines gets lines of about equal length, and pretty text no longer leaves a single short word alone on its last line. Text that Chrome leaves alone (one line, more than six lines for balance, a word wider than the box) wraps as before.
- Components follow the window width as shadcn's `sm:` (640 px) and `md:` (768 px) breakpoints do: below 768 px an input's text is 16 px instead of 14 px, and below 640 px a dialog spans the window less a 16 px margin on each side. `layout::window_at_least` gives an app the same check on the window width, and `layout::container_at_least` on the width left in its `Ui`.
- `IconAtom::new(icon)` puts a crate icon wherever egui takes atoms, such as an `egui::Button`'s content or a `Kbd`. Without `.size(..)` a crate widget draws it at the widget's own icon size, as shadcn does, and other widgets at 16 px. Without `.tint(..)` it draws in the theme's text colour, a crate widget's in the widget's state colour; a text colour that a host `Ui` overrides does not reach it, so tint it there.
- `layout::capped_width`, `layout::overlay_width` and `layout::allocate_overflowing` give an app's own widget the crate's width rules: a width capped to the room or the window and raised to the content's minimum, and a widget wider than its room that overflows instead of widening its column.
- `layout::allocate_item` and `layout::allocate_item_space` place an app's own widget in a `layout::wrap_row` as a crate widget is placed: a widget that does not fit the rest of its line starts the next line, and that line is as high as its own tallest widget. They take the place of egui's `allocate_exact_size` and `allocate_space`; a line that a widget allocated with those starts keeps the height of a taller line before it.
- `components::motion::transition` moves a changing value of an app's own widget as a CSS transition does: over the part's `duration-*` along its `ease-*` curve (150 ms along `ease-in-out` where the style sets neither), and only for a property the part's `transition-*` names (`Transition::intersects`); a part with a `duration-*` and no `transition-*` moves every property along CSS's `ease` (`Easing::Ease`), as the browser does; `Easing::at` gives a curve's eased progress. Under reduced motion (`animation_time` 0), and to or from a value that is not a number, the value jumps at once, and the app is redrawn only while a value moves.
- Buttons, badges, inputs, selects, checkboxes, sliders, switches and tabs fade their colours, focus rings, shadows and disabled fade on hover, focus, press and disable as on the shadcn page: 150 ms along `ease-in-out` where the style names the property (200 ms in rhea for inputs, selects and slider thumbs), and a jump where it does not. A widget that was scrolled away or hidden while it changed, and every widget on a theme, palette or light/dark change, shows its new look at once, as on the shadcn page. `components::motion::transition_color` and `RecipeBox::transitioned` give an app's own widget the same fades, `color::mix_oklab` gives the colour a fade shows between two colours, and with `animation_time` 0 every fade jumps.
- `components::shared::hit_area` gives an app's own widget a click target larger than what it draws, as shadcn's checkbox, switch and slider thumb have: a `layout::row` or `layout::space_between` beside it stays as high as the drawn widget, not as the target.
- `components::shared::widget_info_with_role` gives an app's own widget a screen-reader role that egui's widget types lack, such as alert, alertdialog, navigation or group.
- `layout::stretch_height(ui)` gives a widget in a `layout::row`, `layout::space_between`, a card footer or a dialog footer the height of the row's tallest other widget, as `self-stretch` does in shadcn, for example for a divider between keys. In a `layout::wrap_row` it gives the height of the tallest other widget on the widget's own line. It gives no height in a column or outside these rows.

### Changed
- Widgets you put straight into a `Card::new().show(..)` closure, between the header and content sections, are now spaced like the inside of `card_content`: 12 px apart in vega and touching in the other styles, where before they were the card's section gap apart (24 px in vega). Wrap them in `layout::vstack(ui, GAP, ..)` for a different gap.
- Widgets you put straight into a `Dialog` or `Popover` closure now stack with no gap between them, as the block upstream puts there does, where before they were the panel's gap apart (24 px in a vega dialog, 16 px in a vega popover); the panel's gap stays between them and the header and footer. Wrap them in `layout::vstack(ui, GAP, ..)` for a gap of your own. Free content or a part after `dialog::footer` stops a debug build with an assertion.
- `Input::new` takes any egui text buffer, as egui's `TextEdit` does, and `.hint(..)` takes what egui's `hint_text` takes, so a placeholder can be rich text or carry an image. Code that passes a `&mut String` and a string placeholder builds unchanged.
- A vertical separator in a `layout::row`, `layout::space_between`, a card footer or a dialog footer (`separator_vertical(ui)`, or `Separator` with `SeparatorOrientation::Vertical`) is as tall as the row's tallest other item, as in shadcn; in a `layout::wrap_row` it is as tall as the tallest other item on its line. Before, it took the row's whole height, which never drops below egui's widget height, so beside a label it stood taller than the text, 32 px instead of 14 px in the gallery. In a column, such as a `layout::vstack`, it now has no height, as in shadcn, where before it ran down the whole window, or without end in a `Ui` of unbounded height.
- A theme holds a light and a dark palette and follows egui's mode: apply it once and switch with `ctx.set_theme(egui::Theme::Light)`, or follow the system with `egui::ThemePreference::System`; crate widgets and plain egui widgets change without a second `apply`. `Theme::vega_dark()` and `Theme::vega_light()` are now one `Theme::vega()`, `Preset::theme(mode)` and `Preset::apply(ctx, mode)` lose the mode argument, and `preset::Mode` is gone.
- `Theme::new(style, light, dark, radius)` takes both palettes. The `theme.palette` field is now the two fields `theme.light` and `theme.dark`, with `theme.palette()` for the palette of the current mode and `theme.palette_of(mode)` for either; the boolean `theme.dark` is now `theme.is_dark()`. `MenuColors` and `Theme::menu(..)` are replaced by `Theme::menu_inverted(true)`, which draws menus in dark mode in both modes. A `Theme { .., ..Theme::vega() }` struct literal no longer compiles: take a theme from `Theme::vega()` or `Theme::new(..)` and set its fields on the value, such as `theme.metrics = Metrics { icon: 20.0, ..Metrics::default() }`.
- Text has the ink of Chrome's text, within 5 % in light and in dark mode. Before, text in dark mode drew 3 to 25 % heavier, and a light theme in a context left in egui's dark mode drew its text 10 to 24 % heavier.
- `ButtonVariant`, `ButtonSize`, `BadgeVariant`, `TabsVariant`, `CardSize`, `SwitchSize` and `SelectSize` now hold app cases and are `#[non_exhaustive]`: a `match` on one outside the crate needs a `_` arm. Their setters, `badge(ui, text, variant)` included, take `impl Into<..>`, so they take a built-in case or an app constant, and existing calls compile unchanged. `ButtonVariant`, `ButtonSize` and `BadgeVariant` now implement `Default`.
- `reference::GalleryState::new` and its `mode` field take an `egui::Theme` in place of the removed `preset::Mode`.
- Every icon library now supplies a plain down chevron, up, left and right chevrons and a three-dot icon to `Theme::icons`, as upstream's components use them. The Select trigger icon moved from `chevron_down` to `select_trigger`, and an app builds its own icon set from `IconSlots::all(icon)` instead of listing every slot, so later slots do not break it.
- The browser gallery splits its cards evenly between its two columns: Badge now sits under Button and Kbd under Icons, so the right column no longer runs far below the left one.
- The browser gallery's icon card shows every icon slot and wraps them onto several lines.
- `Theme::state` takes the egui context as its first argument, to read the window width.
- `State` no longer exposes its bits: combine flags with `|` or `State::or` and drop one with `State::without`. `Shift::SelfMinus(n)` is now `Shift::Calc(1.0, -n)`, which also expresses a share of the part's own size such as `translate-x-1/2`.
- `components::shared::RecipeBox` replaces `box_shapes`, `paint_box`, `ring`, `ring_shape` and `corner` for apps that paint their own parts: `RecipeBox::resolve(ctx, &theme, &recipes, state).paint(&painter, rect)` paints fill, border, shadow, ring and outline from a recipe stack, with each corner's radius and each side's border; an outline without a colour of its own is the ring colour at half strength, as shadcn's base styles make it, and an outline that appears fades in from that colour. `components::shared::line_width` gives a border width on the screen's device pixels, and `components::shared::inset_frame` an egui `Frame` that insets content by a fraction of a point.
- `components::shared::part_painter`, `part_opacity`, `part_ui` and `content_ui` replace `style_painter`, `ui_opacity` and `faded`, and take the widget's id after the `Ui`: a part now paints at its own opacity with egui's disabled fade taken out once, and `content_ui` fades a container's content while plain egui widgets in it keep the theme's disabled fade.
- `theme.style` recipes carry more of each style: corner radii per side, the left border, column gaps, text wrapping and alignment, blend modes, visibility, `underline_offset` (the `underline-offset-*` distance of a part's underline below the baseline), and the enter, exit and transition motion values with their `ease-*` timing (`easing`).
- `Theme::shadow` returns every layer of a Tailwind shadow as `ShadowLayer`s (offset, blur, spread, colour, alpha) instead of one egui `Shadow`.
- `components::shared::interaction_state` no longer takes an `enabled` argument: it reads the disabled state from the widget's `Ui`. Apps that paint their own clickable parts call `pressable(&mut response, ActivationKeys::..)` for focus on press and the element's own keys, and use `text_entry_state` for a field that takes typed text.
- A mouse or touch press now focuses buttons, checkboxes, switches, slider thumbs, tab triggers and the select trigger without showing a focus ring, as the browser does; the ring shows only after the focus moved by keyboard, while an input shows it on any focus.
- Keys act as on shadcn's elements: Space clicks a button when released, Enter no longer toggles a checkbox, Enter and Space no longer move a focused slider to the mouse pointer, and pressing a tab selects it on the press.
- `Input::id_source` is removed; use `Input::id_salt`, which takes the same string.
- `components::shared::line_box` is removed. `components::text::TextLook` resolves a part's text from its recipes and lays it out and paints it as the crate's own widgets do: `.label(..)` adds it as an egui label, `.layout(..)` returns a `TextBlock` to paint, `.color(..)` sets its colour, `.resolved_color(ui)` reads it and `.leading(Leading::Field)` places it as in a text field; `TextLook::line_height` is the height of one line.
- `components::text::content_scope` hands a container's text size, line height, colour, font weight, letter spacing and upper case to the crate text inside it; text that sets its own keeps it.

### Fixed
- A character the theme's font lacks now draws in Inter, as the browser falls back to another font: with Geist (preset b2D0wqNxT) the Kbd keys ⌥ and ⌃ showed as empty boxes. This holds for body and heading text at every weight, and for Monospace text when the body font is a mono font.
- A theme or preset with other fonts, applied while the app draws (a preset picker, a theme switch in app code), now redraws the window in its fonts right away; before, the screen kept the old fonts until the next mouse move or key press. Applied before the first frame (in eframe's app creator, on `cc.egui_ctx`), the first frame already shows them.
- `Preset::apply` logs each fallback warning (such as `shadcn-egui: font "geist" needs the "font-geist" feature; using "inter"`) once per egui context; before, every apply of the same preset logged the same lines again. `Preset::theme` still logs them on every call.
- The gallery example starts in its preset's fonts; before, its first frame showed the labels of the "Checkbox, Switch, Slider and Select" group on two lines, which made the group jump in height on start-up.
- The thumb of a disabled slider or switch now shows one flat colour, as in the browser; before, the coloured range or track showed through it, so half of a disabled slider's thumb looked grey and a disabled checked switch's thumb looked lighter than on the shadcn page. A disabled slider's range likewise no longer shows the track through it, which made it a little lighter in dark mode and darker in light mode.
- A disabled checked checkbox or switch now shows one even colour, as in the browser; before, its border drew as a lighter ring around the faded box, because the faded border was painted over the faded fill. The same holds for every faded box with a border, such as a disabled input, select, textarea or slider thumb, and for a popover, tooltip or dialog while it fades in.
- An input's placeholder and typed text now stop at the edge of the text area, as in the browser; before, a wide letter of the placeholder could reach into the field's padding, and typed text up to a point into it. In a full input, the text cursor after the last letter now stays inside the text area, as in the browser, where before it sat on its edge.
- An input's placeholder that is too long for the field now shows as many letters as fit and is cut at the edge of the text area, as in the browser; before, it ended early with `…`. A line break in an input's placeholder is dropped, as in the browser, where before only the first line showed.
- A textarea's text and placeholder now reach into the field's padding before they are cut at its border, as in the browser; before, a letter wider than the field was cut a point past the text area.
- The rounded corners of a box with a border, such as a checked checkbox, a switch, a slider thumb or an alert, no longer show a dark seam of the box's background along the outside of the border; the edge now blends the border into the page as Chrome does.
- An alert in egui's `horizontal_wrapped` that does not fit the rest of its line now starts the next line, as a card there does and as an alert in `layout::wrap_row` already did; before, it ran past the right edge of the row.
- A screen reader now hears that a button, checkbox, switch, select, input or textarea drawn with `.invalid(true)` holds an invalid value, as with shadcn's `aria-invalid`; before, only the red border showed it.
- The mouse pointer over a disabled checkbox, switch, select or textarea, or over the label of a disabled control, now shows the not-allowed cursor, as on the shadcn page; before, it showed the normal arrow. A disabled input keeps the normal arrow, as on the shadcn page.
- A row of small widgets in `layout::row`, `layout::space_between`, `layout::form_row` or a card footer is now as high as its tallest widget, as in shadcn; before, it was at least egui's widget height (36 px in vega), so rows of badges or icons left extra space above and below, and what follows them now moves up. A row with a checkbox, a switch or a slider is as high as the control itself, as in shadcn, not as its larger click target, which still takes clicks around the control. A `form_row` is as high as its label or its control, no longer at least one text line.
- An input narrowed to its smallest width whose placeholder starts with a letter wider than `M`, such as `W`, no longer takes clicks and hover about half a point left of its box: the field keeps to its box and cuts the letter inside it, as Chrome does.
- A screen reader now finds a card's header, content and footer inside the card's panel, as in shadcn; before, they sat beside an empty panel.
- A fade or a hover mix that involves a very saturated theme colour, such as destructive, now shows the colour the browser shows, also where that colour is see-through, as in a faint destructive background or a half-strength focus ring; before, a fade from primary to destructive passed through a duller red halfway. Hover colours that mix a grey theme colour with a coloured one now also take the hue the browser takes. A colour an app sets itself still mixes as that exact colour.
- A light/dark switch with `ctx.set_theme(..)` that an app makes in the middle of a frame, without user input, no longer leaves a frame on screen whose widgets above the call show the old mode and those below it, or a plain egui window opened after it, the new one: the crate has egui redo the frame and redraw. This also holds when no shadcn-egui widget follows the call, which before kept the old mode on screen until the next input; in an app that drives egui with its own `begin_pass`/`end_pass` loop, only a shadcn-egui widget after the call can catch the switch.
- The Switch thumb slides with shadcn's timing, 150 ms along the ease-in-out curve; it took 100 ms at an even pace before. With `animation_time` set to 0 it jumps.
- A shadcn-egui `Button`, `Badge` or `Tabs` list placed with `ui.add_sized` or in a `Layout::top_down_justified` column now takes the full width there, as an egui button does, with its label centred; before, it kept the width of its label. A `Tabs` list shares the width among its triggers.
- In a window narrower than 640 px a dialog footer now stacks its buttons full width, the last one on top, as shadcn does on a phone; before, it kept them in a row.
- In a dialog footer at least 640 px wide, buttons of different heights line up at their top, as in shadcn; before, a small button sat centred beside a default one. A `Label` or a `layout::vstack` of text there shrinks to the room the buttons leave and wraps, as in a `layout::row`, instead of pushing the buttons past the footer's end.
- A `dialog::footer` in a `Ui` of unbounded width is as wide as its buttons; before, it took an infinite width. In a window narrower than 640 px its stacked buttons there are all as wide as the widest one, as in shadcn.
- Buttons in a dialog footer, widgets in the action of a card header and widgets on the right of a `layout::space_between` row, such as the actions of a card footer, now show in the order the code adds them, as in shadcn, with the last one at the right; before, they showed in reverse order. Apps that added the primary action first to see it last must now add it last, after Cancel.
- In a `layout::wrap_row`, items placed before a taller item are now centred on their line, as in a `layout::row`; before, they sat at the top of the line, as the small icon buttons before the large one did in the gallery. A line that starts with a shadcn-egui widget or a `layout::vstack` is now as high as its own tallest item, even after a taller line; before, it kept the taller line's height. A line that starts with a plain egui widget still keeps the height of a taller line before it and centres its items in that height.
- A plain egui label in a `layout::wrap_row` now takes its own height and is centred on its line, and a label that does not fit the rest of a line moves to the next line whole; before, a label after a taller item stood as high as that item, and a long label continued on the next line as running text. A plain egui label longer than a whole line now runs past the line's end instead of wrapping, where shadcn would wrap its text.
- A shadcn-egui `Label` longer than a whole line of a `layout::wrap_row` now takes the line's width and wraps its text inside it, as in shadcn, and the next item starts the line below it. Before, it ran past the line's end on one line, 355 px wide in a 200 px row.
- A shadcn-egui `Label` wider than its column now wraps its text at the column's width, as in shadcn; before, it ran past the column on one line, 355 px wide in a 120 px column. In a `layout::row`, `layout::space_between` or a card footer it shrinks to the room the other items leave, not below its longest word, and wraps there, as a `layout::vstack` of text does. In a plain egui `ui.horizontal` it follows the text wrap mode of that `Ui`, as an egui label does, and stays on one line by default.
- A horizontal separator in a `layout::vstack` that fits its `layout::row`, `layout::space_between` or card footer now spans the stack, as in shadcn; before, it had no length there. Where the text of such a stack changes, the change shows on the next frame without the text first appearing wrapped at the old width.
- A `layout::vstack` of text that fits its `layout::row`, `layout::space_between` or card footer no longer lays out every frame twice and no longer keeps the app redrawing while nothing changes. Before, this happened where the stack's widest text was less than half a pixel wider than a whole number of pixels, such as 243.06 px.
- A `layout::row` in a `Ui` of unbounded width no longer lays out every frame twice where one of its cards or `layout::vstack`s holds an egui widget that fills whatever width it gets, such as `ui.add_sized([f32::INFINITY, 20.0], egui::Separator::default())`.
- A card whose footer holds a `layout::space_between` no longer stops the app with "Negative desired size: [NaN 36.0]" in a `layout::row` or `layout::space_between`; it is as wide as its content where the row has room. A `layout::space_between` in a `Ui` of unbounded width is now as wide as its two sides; before, it took an infinite width and its right side was not drawn.
- A horizontal separator in a `layout::vstack` inside a `layout::row` no longer stops the app with "Negative size: [NaN 0.0]", for the crate's `separator(ui)` as for egui's `ui.separator()`. egui's separator there makes the stack take the room the row's other items leave, as it fills a plain egui row.
- After a theme with another body font is applied, `layout::vstack`s that wrap their text in a `layout::row`, `layout::space_between` or card footer share the row's width by the new font's text widths. Before, where a stack kept its size across the switch, the row kept the old font's split, so a stack could wrap text it had room for.
- A card in a `layout::row`, `layout::wrap_row` or `layout::space_between` is now as wide as its content and shrinks, wrapping its text, when the row has no room for it, as shadcn's card, which sets no width, does in a flex row; before, it took the whole rest of the row, pushing a button after it past the row's end or onto the next line of a `wrap_row`. As in shadcn, a card narrower than its content cuts that content off at its edge instead of letting it run past, in a row as in a column, and in a row it shrinks to the room left even below its longest word. In a column a card still spans the available width, and in a `Ui` of unbounded width it now takes its content's width instead of only its padding.
- A `layout::row`, a `layout::wrap_row` or a `layout::vstack` in either, shown in an `egui::Area` that measures its size again (`Area::sizing_pass(true)`), no longer lays out the measuring frame twice and the frame after it twice. Before, each such measurement cost two extra layout passes.
- A card title, description or content in the footer of a small card (`CardSize::Sm`) now takes the small card's look, as in its body, for example its smaller title text; before, the footer drew them at the default size.
- Text inside popover, tooltip, dialog and card content now takes the container's font weight, letter spacing and upper case, as in shadcn, as it already took its size and colour; text that sets its own keeps it. Text of another size than the container keeps the container's letter spacing in px, as the browser does, not the same share of its own size.
- The underline of a hovered link Button or link Badge sits where Chrome draws it: 4 px below the baseline, as the style's `underline-offset-4` sets, and a tenth of the font size thick (1 device pixel at 1x, 2 at 2x). Before, it was one border width thick at the bottom of the line.
- At a display scale of 1.5, borders are as wide as Chrome draws them: a 1 px border is one device pixel wide instead of one and a half, and a 2 px border three. The text in an input and the content of popovers, dialogs, tooltips and select lists no longer start one device pixel right of where Chrome puts them.
- Crate text is spaced as Chrome spaces it: letters keep the widths of the weight on screen and kerned pairs such as "Te" or "fo" sit closer, also where the colour changes between the two letters. Before, text in Figtree, Manrope, Merriweather, Montserrat, Nunito Sans, Outfit, Oxanium, Public Sans, Raleway, Source Sans 3, Space Grotesk and DM Sans, and every bold or medium text, took the letter widths of another weight, up to 20 px off over a 110-character line. Buttons, badges, tabs and select values sized by their label are therefore up to 4 px wider or narrower than before.
- Text in Inter, DM Sans, Merriweather and Nunito Sans takes the letter shapes Chrome draws for its size, as these fonts carry a design per size: Inter headings and 16 px inputs are slimmer and tighter, and DM Sans text at every size is no longer drawn in its 9 px design.
- In an Input, the caret, the selection and a mouse click land between the characters where Chrome puts them. Before, they stopped up to one device pixel left of the character edge, and the width of crate text could end up to one device pixel short.
- Wrapped crate text breaks its lines where Chrome breaks them: spaces at the end of a line no longer push the last word to the next line, and a word wider than the box overflows instead of being split.
- Wrapped crate text also breaks where Chrome does after an em or en dash, at a zero-width space, at a soft hyphen and between Chinese or Japanese characters. At a soft hyphen that ends a line it draws a hyphen, as the browser does, and elsewhere a soft hyphen stays invisible. Selected or copied text is the text as written, without the drawn hyphen or an added line break.
- A line of wrapped text ends at the same word as in Chrome when the box is not a whole number of pixels wide or a kerned pair sits at the line end; before, a line could take one word more or less than in the browser, as in Playfair Display, Lora and IBM Plex Sans.
- In fonts with a weight axis, such as Nunito Sans and Source Sans 3, kerned pairs sit exactly as close as in Chrome; before, some pairs stood a fraction of a pixel further apart, enough to end a line one word early. Text in these fonts can shift by one device pixel.
- Balanced text (`text-balance`) breaks as in Chrome at every display scale, including 1.25 and 1.75; before, a balanced line at such a scale could end one word off.
- Text sits on the pixel row Chrome puts it on: in Inter, badges, tooltips, extra-small buttons and the text in inputs (typed and placeholder) moved 1 px down, card titles 3 px down, descriptions and help text 2 px down and dialog titles 1 px up, while buttons, tabs, select triggers, select lists and labels kept their place. With another font, text moves up to 2 px up or down, as the font crates no longer carry a per-font vertical offset (`FontFiles::y_offset_factor` is 0 for every font).
- Text on a line height that is not a whole pixel, such as descriptions in the lyra and mira styles and small buttons in nova, sits on Chrome's pixel row on every wrapped line, and what follows it starts where the browser starts it; before, the third line of a lyra card description sat 1 px low. Selecting text in a label highlights the line the text sits in, not a band up to 2 px lower.
- Wrapped text on a line height that is not a whole pixel, placed below other such text, puts every line on Chrome's pixel row; before, a line could sit 1 px low, as the second line of the notification card's description in the lyra and mira styles at phone width.
- A card footer's text now takes the card's text size, not only its colour.
- The text of a small nova button sits 1 px higher at 1.5x display scale, on Chrome's row: its line height is now its 12.8 px text size times the ratio of `text-sm`, as in the browser. Mira badges and keyboard keys inside a container with its own text size take that container's line height.
- An input's caret is 1 px wide in the text colour and as tall as the font, and its selection highlight is as tall as the text line, as in Chrome; before, the caret was 2 px wide in the ring colour and both ran 3 to 6 px taller. On a phone-width window the text in nova and rhea inputs moved 1 px up to Chrome's row. Where a font's line is taller than the input's content box, as Source Sans 3 in a phone-width nova or rhea input at 1.5x and 2x, the text, caret and selection now centre on Chrome's rows instead of sitting 1 px low.
- Plain egui text fields under the theme draw a 1 px caret in the text colour.
- The label of a `layout::form_row` now has the look of a `Label`: the style's label font, weight and colour, on Chrome's pixel row, instead of egui's plain body text.
- Shadows now match the browser: popovers, select lists, dialogs, cards, tabs and controls draw every layer of their Tailwind shadow with its negative spread and the browser's soft blur. Before, a maia popover's shadow stuck out 12 px too far on each side, and the other styles' overlay shadows had a hard, short edge and lacked their second layer.
- The shadow and focus ring of a popover, select list or dialog now lie under the panel and its content, as in the browser, instead of over the panel's outer edge and over content that runs past it.
- A tooltip now shows the border, ring, shadow and per-corner radii that a style or an app sets on `theme.style.tooltip_content`, and a slider range and the tabs line indicator follow their own recipe's radius and border; a slider range's end is square under the thumb, as in the browser, instead of taking the track's rounding.
- A shadow no longer shows through a transparent or translucent box: the light vega input, select trigger and checkbox no longer look grey inside, and dark-mode switches, inputs and outline buttons no longer darken their translucent fill.
- Plain egui widgets in a disabled area now fade by the style's disabled opacity (`disabled:opacity-50`) instead of egui's own value, and a style's `disabled:opacity-*` on a part shows at exactly that value inside a disabled area.
- A focus ring shown after keyboard focus no longer disappears when the mouse drags a scroll bar or presses the focused widget again, and a key pressed on a widget focused by a click now shows its ring, while a Ctrl, Alt or Command shortcut does not, as in the browser.
- Rounded corners now paint the focus ring under the box's edge, as the browser does, so the ring's corner pixels match shadcn's.
- A checked checkbox with keyboard focus now shows the focus border instead of the checked border, as shadcn does; so does a checked switch in the styles that give it a checked border.
- The lines of a `layout::wrap_row` are now exactly the gap apart; before, a line of badges or other items lower than a button took a button's height, so its lines stood further apart than the gap.
- In the settings example, rows of buttons and badges wrap onto further lines in a narrow window instead of running past the card.
- A `layout::vstack` inside a `layout::wrap_row` now moves to the next line as a whole when it does not fit, as a flex item does, instead of running past the right edge.
- In the luma and rhea styles, an invalid switch that is checked now shows the red invalid border instead of the checked border, as shadcn does.
- A Button or Badge with an icon and an empty text is no longer one gap wider than the icon and its padding, as in the browser, where empty text takes no room.
- A `layout::vstack` inside `layout::row`, `wrap_row`, `space_between` or a card footer now grows to its widest child, as a flex column does: an input or select wider than the room left pushes the row's next children aside instead of being covered by them.
- At phone width in the luma, vega and maia styles, a tab list wider than the page column no longer widens the card under it; the list runs past the column's edge as in the browser, and the card keeps the column's width.
- An input's placeholder now has the size of the typed text: 16 px below 768 px, and 12 px in the lyra and mira styles, instead of always 14 px.
- `Input::max_width(f32::NAN)` now gives the narrowest field instead of the default width.
- An input in a column narrower than its smallest width now runs past the column's edge instead of widening the column and the widgets in it.
- A select list whose options are wider than the window now stays inside the window and wraps the long option texts, instead of running past the window's edge; its minimum width is now the trigger's width, not 2 px more.
- A select trigger whose longest option, or whose `.width(..)`, is wider than the room left in its column now stays inside the column and cuts its text off, instead of running past the window's edge; in a column narrower than its padding and chevron it runs past the column's edge without widening the column.
- In a `layout::row`, `layout::wrap_row`, `layout::space_between` or a card footer, an input, select, slider or tab list wider than the room left no longer covers the widgets after it: they now follow it, as in the browser. Wide content in these rows, such as a long label, no longer widens the column and the widgets in it; it runs past the column's edge.
- A `layout::vstack` with wrapping text inside `layout::row`, `layout::space_between` or a card footer now narrows as a flex column does: its text wraps in the room the row's other widgets leave, and several stacks share that room as in Chrome. Before, the text wrapped at the whole row's width, and the widgets after it ran past the row or lay over the text. The split follows when a stack's text, an image in it, its font or the display scale changes.
- A `layout::vstack` in a `StripBuilder` or table cell now fills the cell and wraps its text at the cell's width, as a grid item does; before, it took only its content's width. A widget wider than its strip cell inside a `layout::row` now runs past the cell instead of pushing the row's next widgets aside.
- Plain egui widgets under the theme, such as egui's own buttons, text fields and windows, draw their 1 px outlines on whole device pixels at every display scale, as crate widgets do; at 1.5x the outline was one and a half device pixels wide and blurred. The width also follows a later change of the display scale.
- The `build-ui` skill now says how a design's `gap-N` maps to a `StripBuilder`: its item spacing is N×4 px, and 0 without a gap. Before, strips built from it kept egui's 8 px between cells where the design had none.
- The `build-ui` and `port-component` skills said to regenerate snapshot PNGs with `UPDATE_SNAPSHOTS=1` alone, which keeps the old pixels of 1 px borders and rounded corners while the test passes. They now say to delete the PNGs a change touches first.

## 0.6.0 - 2026-10-17
### New
- `Tabs::width` makes a tab list wider than its labels: `.width(f32::INFINITY)` spans the available width, as `<TabsList class="w-full">` does, and a width in points sets the list to that width; the triggers share the width in equal parts. A trigger whose label needs more keeps its own width, and without the option the list stays as wide as its labels. (#18)

## 0.5.0 - 2026-10-16
### New
- The component gallery runs in the browser at
  https://oetiker.github.io/shadcn-egui/ and is updated with each release.
  A link such as `?preset=bIkeymG&mode=dark` opens it with that preset and mode.
- Every colour, size and spacing of every component can be changed through
  `theme.style`, for example a filled `primary` active tab with a solid 2 px
  focus ring. `Rule::important(When::all(State::SELECTED), value)` adds a
  rule ranked `Rule::IMPORTANT`, as a Tailwind `!` class is: it beats every
  rule of the style that is not important. A rule the style itself marks
  important still wins over it where that rule also names a state, such as
  hover. (#6)
- `Popover::side_offset` and `Select::side_offset` set the gap between the
  trigger and the popup; the default stays 4
  (`components::shared::DEFAULT_SIDE_OFFSET`). (#6)
- An `opacity` set in `theme.style` on any part now fades that part and
  everything inside it, multiplied as in the browser and also inside a
  disabled `Ui`: a badge, card, dialog
  (its backdrop too), popover, tooltip, separator, tab list, select list,
  checkbox tick, select chevron or select tick. Before, only the outer part
  of a button, input, checkbox, switch, slider, label, select trigger or tab
  took its `opacity`. A custom component fades a container part's content
  with `components::shared::faded`. (#6)
- Inside a disabled area (`ui.add_enabled(false, ..)`, `Ui::disable`), a
  part whose style sets a `disabled:` opacity is drawn at the disabled fade
  alone, as in the browser, even where `theme.style` also gives it a base
  opacity. A part without a `disabled:` opacity keeps its own opacity on top
  of the disabled fade. (#6)

### Changed
- The Tab key now stops once per tab list, on the selected tab, and the next
  Tab leaves the list; before, it stopped on every tab. The arrow keys, Home
  and End still move between the tabs.
- In a line tab list (`TabsVariant::Line`), a focused tab that is not active
  shows its label in the foreground colour and a 2 px underline in the ring
  colour, in every style, and no longer draws a rounded ring around itself.
  The active tab looks the same focused or not. (#6)
- In the luma and rhea styles, the dialog's close button sits on a round
  disc in the secondary colour, as on the shadcn site. (#6)
- The separator's thickness comes from the style's `separator` recipe. An app
  that changed `metrics.border` to make separators thicker now changes
  `separator.height` (horizontal) or `separator.width` (vertical) instead. (#6)
- Replacing a whole recipe on a `Style` now needs a `*`:
  `*style.button = Recipe { .. }`. A `let` array of recipes for `pick`
  needs it too: `[&*style.button, &*style.button_size_sm]`. Setting one
  value, as in `style.button.height.base = Some(36.0)`, is unchanged.
- `Recipe` has the new fields `height_inset`, `outline_width` and
  `outline_color`, and `Style` the new recipes `separator` and
  `tabs_trigger_after` (the line tab underline). Code that builds either
  with a struct literal needs `..Default::default()`. (#6)
- `components::shared::disabled_painter` is gone. A custom widget fades a
  disabled part with `style_painter(ui, &[stack], state)`, which takes the
  fade from the part's recipe (`disabled:opacity-50`). (#6)
- `Input::id_salt(..)` gives a text field a fixed id from any salt, such as
  `format!("row{i}")` for a field per row. `Input::id_source(..)`, which
  took only a string literal, still works but warns that it is deprecated.
- `Badge::icon` and `Badge::icon_end` take any icon reference, such as
  `&Theme::current(ctx).icons.check`, not only an icon that lives for the
  whole program.
- In `shadcn-egui-core` (re-exported by `shadcn-egui`), `Icon::segs()` and
  `Icon::fill_mesh()` are replaced by `Icon::layers()`, an `IconLayers`
  iterator that yields each layer of an icon (`IconLayer`) with its strokes,
  its fill and its `alpha`. Code that draws icons itself paints each layer
  at its `alpha`; `paint_icon` and `IconView` already do.
- A rule pushed into `theme.style` with a rank made of variant bits only now
  loses to the style's own rule for the same state. Ranks now also count
  selector specificity, as the browser does, so a `data-[size=sm]:` rule
  beats an `md:` rule and a `placeholder:` text colour beats a `dark:` one;
  the `Rule` documentation lists what to add, or use `Rule::important`.
- Setting `icon_size.base` in `theme.style` no longer changes the icon size
  of buttons, select triggers, select items, select scroll buttons and tab
  triggers. Assign `icon_size = Prop::fixed(..)` instead.
- The installed `shadcn-egui` Claude Code plugin now takes about 100 KB on
  disk instead of a full copy of the repository with its font and icon
  data, about 40 MB per installed version.

### Fixed
- The Hugeicons icons `ARROW_BIG_RIGHT_DASH`, `HAMBURGER_01` and
  `RIGHT_TO_LEFT_LIST_BULLET`, and the Tabler icon `BRAND_PARSINTA`, drew
  their faded parts (the arrow's dash, the burger's bun top and seeds, the
  list's middle line and bullets, a quarter of the Tabler ring) at full
  strength. They now draw them faded, as on the web.
- Applying a theme over an app's own fonts (`apply_with_fonts`, or `apply`
  after the app's own `ctx.set_fonts`) removed `shadcn-body-400` and the
  other theme faces from the app's own font families, and dropped every app
  font whose name starts with `shadcn-`. Both now stay.
- With headings of different sizes in dark and light mode, replacing the
  fonts with `ctx.set_fonts` left one mode's headings in the body font even
  after the theme's fonts were back, and gave a dark-mode screen the light
  heading size for a frame. Each mode's headings now return to the heading
  font at their own size.
- A `FontSource::Variable` whose `wght` range runs backwards or has a NaN
  bound crashed the app with `min > max, or either was NaN` when the theme
  was applied. A backwards range now gives every weight its end, and a NaN
  bound is ignored.
- The crates.io pages of the font, icon and core crates now show a README,
  keywords, a category and a documentation link; before they were empty.
  Each README names the `shadcn-egui` feature that enables the crate and
  the licence of its font or icon set.
- A popover whose style recipe an app replaced whole
  (`*style.popover_content = Recipe { .. }`) showed each word on its own
  line; it is now as wide as its content. Buttons, badges, inputs, select
  triggers, tab lists, checkboxes and switches in the same case are no longer
  0 px high, and checkbox ticks, select chevrons and the check mark of the
  selected option no longer shrink to a dot. (#6)
- In the mira style, the open select list showed a tiny dot next to the
  selected option; it now shows a check mark. (#6)
- An app that held or copied several styles in one function could crash
  with `thread '<unknown>' has overflowed its stack`, mostly on worker
  threads and in WebAssembly, where the stack is 1 to 2 MiB. Each `Style`
  now takes a few hundred bytes of stack instead of about 110 KB.
- Building an app with Rust 1.99 no longer prints
  `warning: the following packages contain code that will be rejected by a future version of Rust: shadcn-egui v0.4.0`.

## 0.4.0 - 2026-10-13
### New
- A gallery example shows every component in each variant and size, under
  a preset you paste as a code or pick part by part (style, colours, fonts,
  icon library, radius, menu), in light or dark mode. Run it with
  `cargo run --example gallery --features fonts-all,icons-all`; an app shows
  the same screen with `reference::gallery_ui`.
- `Preset::from_code("b…")` reads a preset code copied from ui.shadcn.com,
  and `preset.apply(ctx, Mode::Dark)` sets up the app with its style, base
  colour, theme, chart colour, fonts, icon library, radius and menu colours.
  `Preset::default()` is the site's default (Nova, neutral, Inter, Lucide);
  `to_code()` gives the code back. Codes from shadcn-svelte.com are not
  supported: that site numbers colours and icon libraries differently.
- When a preset asks for something this build cannot show, the app uses a
  stand-in and logs a warning such as
  `shadcn-egui: font "geist" needs the "font-geist" feature; using "inter"`.
  The Sera style becomes Nova, the gray base colour, theme or chart colour
  (ui.shadcn.com has no colours for gray) becomes neutral or the base colour,
  and a font or icon library whose Cargo feature is off becomes Inter or
  Lucide. The translucent menu colours draw as the default or inverted menu
  colour, because egui cannot blur what lies behind a menu.
- With the Lyra or Sera style every corner is square, whatever radius the
  preset names, as on the shadcn site.
- A translucent menu colour always highlights menu items with the subtle
  accent, also when the preset asks for the bold one, as on ui.shadcn.com.
- An open Select list draws in the preset's menu colours: with the
  `inverted` menu colour it is dark also on a light page.
- Every font of the shadcn create page is available, each behind its own
  feature named after the font (`font-geist`, `font-jetbrains-mono`,
  `font-playfair-display`, …), and a preset that names the font uses it.
  The `fonts-all` feature turns them all on. A preset that names a font
  whose feature is off renders in Inter and logs a warning.
- The font crates carry the font's own licence next to MIT: `MIT AND OFL-1.1`
  for most fonts, `MIT AND Apache-2.0` for the Apache-licensed ones.
- The checkbox tick, select arrow and dialog close button follow the preset's
  icon library: Lucide by default, and Tabler, Phosphor, Remix Icon and
  Hugeicons with the features `icons-tabler`, `icons-phosphor`,
  `icons-remixicon` and `icons-hugeicons` (`icons-all` for all). Every icon of
  each set is available as a constant, for example
  `shadcn_egui::icons::tabler::HOME`.
- Filled icons (Phosphor, Remix Icon) are drawn with smooth edges, also when
  faded for a disabled widget or a translucent menu.
- `Palette::from_upstream(base, theme, chart, dark)` gives the palette the
  shadcn site builds for a base colour, a colour theme and a chart colour,
  for example `Palette::from_upstream("stone", "blue", "rose", true)`.
- `Palette` has the five chart colours (`chart-1` … `chart-5`) as `chart`.
- The `settings` example has a toolbar with a style select (vega, nova, maia,
  lyra, mira, luma, rhea), a Dark/Light tab pair and a radius slider from 0 to
  20 px, so the look can be changed while the window is open.
- `Slider` with one thumb, horizontal or vertical. A click or drag sets the
  value, the arrow, Page Up/Down, Home and End keys step it, and
  `.enabled(false)` draws it at half opacity and ignores input.
- Button sizes `Xs`, `IconXs`, `IconSm` and `IconLg`, and leading or trailing
  button icons. Buttons also show the expanded, invalid and has-popup states.
- Badge variants `Ghost` and `Link`, and leading or trailing badge icons.
- `SwitchSize::Sm` (24 x 14 px) and `Tabs::new(..).variant(TabsVariant::Line)`,
  which draws an underline under the active tab.
- `Input::invalid`, `Checkbox::invalid`, `Switch::invalid` and
  `Select::new(..)` options `.width(..)`, `.size(SelectSize::Sm)`,
  `.placeholder(..)`, `.invalid(..)` and `.enabled(..)`; `Dialog` gets
  `show_close_button(false)`.
- `Card::new().size(CardSize::Sm).footer(..).show(ui, ..)` with
  `card_header`, `card_header_with_action` and `card_content`, and
  `popover_header(ui, title, description)`; the card footer is a tinted strip
  reaching the card edges in nova.
- `separator_vertical` draws a vertical line.
- `Palette::with_bold_menu_accent()` for shadcn's `menuAccent: "bold"`.
- `Metrics` has new fields `line_xs`, `line_sm`, `line_base` and `line_lg`
  (Tailwind's line heights for the text sizes), and `Theme::line_px(TextSize)`
  returns the line height for a text size.
- `Theme::vega_dark()` and `Theme::vega_light()` for the default vega style.

### Changed
- The Claude Code plugin is now called `shadcn-egui` and builds on the
  crate instead of copying code into the project; its skill `build-ui`
  builds a UI and `port-component` ports a missing component. It installs
  from the release tag, so it updates only with a crate release. Remove an
  `egui-shadcn` install with `/plugin uninstall egui-shadcn@egui-shadcn-dev`
  and `/plugin marketplace remove egui-shadcn-dev`, and install the new
  plugin with `/plugin marketplace add oetiker/shadcn-egui` and
  `/plugin install shadcn-egui@shadcn-egui`.
- The crate is published on crates.io as `shadcn-egui`: add it with
  `cargo add shadcn-egui` and change `egui_shadcn::` to `shadcn_egui::` in
  your imports. Copying the component module into a project is no longer
  supported.
- The default font is Inter, as on the shadcn site, so all text looks
  different from 0.3. Oxanium remains available through the `font-oxanium`
  feature.
- Medium and semibold text (button labels, badges, tabs, card and dialog
  titles) now renders at its real weight; before, every weight looked like
  regular text.
- Text in Inter and Oxanium sits up to one pixel higher in some sizes, for
  example in badges and tooltips.
- Card and dialog titles use the theme's heading font, which is the body
  font unless `Theme::fonts(body, Some(heading))` sets another one.
- An app that installs fonts of its own calls
  `Theme::apply_with_fonts(ctx, its_font_definitions)` instead of
  `Theme::apply`; this keeps the app's fonts next to the theme's.
- `Theme::apply` sets egui's light and its dark style alike: text sizes,
  spacing and colours that an app set with `ctx.set_style_of` or
  `ctx.style_mut_of` before the call are overwritten in both modes.
- `Theme` has the new public fields `style`, `fonts`, `icons` and `menu`, so
  a `Theme { .. }` struct literal written for 0.3 no longer compiles; build
  themes with `Theme::new(..)` and set the rest with `Theme::fonts(..)`,
  `Theme::icons(..)` and `Theme::menu(..)`. Checkbox, Select and Dialog draw
  the icons of the theme, so a preset's icon library changes them.
- A `Palette { .. }` struct literal written for 0.3 no longer compiles,
  because `Palette` has the new field `chart`; start from `Palette::light()`,
  `Palette::dark()` or `Palette::from_upstream(..)` and change single fields.
- `Button::icon` and `Button::icon_end` accept any icon reference, not only
  constants.
- Icon data you generated with 0.3 no longer compiles with 0.4. Use the
  icons in `shadcn_egui::icons` (Lucide, and the other sets behind their
  features) or regenerate your own.
- Remix Icon stays at version 4.8.0, its last release under the Apache-2.0
  licence; later releases forbid redistribution as an icon pack.
- Components now take their sizes, colours, radii and shadows from a shadcn
  style. `Theme::new(Style::vega(), Palette::dark(), 10.0)` gives the classic
  look and `Style::nova()` the compact one, matching a web client set up with
  the same `style` in `components.json`; `Style::maia()`, `lyra()`, `mira()`,
  `luma()` and `rhea()` are available too, but are not covered by the snapshot
  tests.
- Controls look slightly different from 0.3 even with vega: destructive
  buttons and badges are light red tints instead of solid red, hovered Ghost
  and Outline buttons use the muted fill, and cards and popovers draw a thin
  outline ring instead of a border. Controls are 36 px high in vega and 32 px
  in nova, with 10 px side padding.
- `Theme` is `Clone` and no longer `Copy`, so code that reuses a theme value
  must call `.clone()`.
- `card_title` and `card_description` return the label's `Response`. Where
  such a call ends a block that must return nothing, add a `;`.
- The new `ButtonSize` and `BadgeVariant` variants (see New) break a
  `match` that lists every variant of these enums; add the new arms or a `_`
  arm.
- The `sm` to `4xl` corner radii scale with `radius` by a factor
  (`rounded-xl` is 1.4 x radius), as in current shadcn. At the default radius
  of 10 px, small, medium, large and extra-large corners look as before;
  larger radii now round more.
- `Popover::width(..)` and `Dialog::width(..)` set the width of the whole box
  including its padding, so existing callers get narrower content.
- Native egui widgets such as `ui.button(..)` take their height, padding and
  spacing from the style's default button and tabs gap: a native button is
  36 px high in vega and 32 px in nova, like the crate's own buttons.
  Applying a style that sets no button height brings back egui's default
  height instead of keeping the previous theme's.
- Disabled controls are drawn at half opacity both with `.enabled(false)` and
  inside a disabled area (`ui.add_enabled(false, ..)`, `Ui::disable`). A
  disabled slider or switch shows its track through the thumb.
- Buttons: a pressed button moves down by 1 px, a hovered Link button is
  underlined, and a disabled button is drawn at half opacity instead of being
  blended toward the page colour. Keyboard focus draws a 3 px ring at the
  button's edge and turns its border to the ring colour.
- Badges are 20 px high with fully rounded ends.
- Text inputs have a 3 px focus ring, and the border is the `input` colour at
  rest and the ring colour on keyboard focus. `.invalid(true)` draws a red
  border and ring, and `.enabled(false)` draws the field at half opacity and
  ignores typing.
- Checkboxes are a 16 px box with a 1 px border, a checkmark icon, a soft
  shadow and a 3 px focus ring, and the click target reaches 12 px to each
  side and 8 px above and below. `.invalid(true)` and `.enabled(false)` work as
  for inputs.
- Switches have a 32 x 18.4 px track, a round thumb inside the 1 px border
  and a 3 px focus ring, with the same enlarged click target as checkboxes.
  `.invalid(true)` and `.enabled(false)` work as for inputs, and the track or
  thumb casts the shadow the style sets (the track in vega).
- Labels are 14 px text with no extra line height, and a label shown with
  `Label::new(..).enabled(false)` is drawn at half opacity. Separators are
  exactly 1 px thick and add no spacing of their own.
- Helper text from `label::description`, popover headers and tooltips use the
  line height of the web version (20 px for 14 px text, 16 px for 12 px), so
  they take a little more room. Popover titles and descriptions take their
  own size and line height from the style, which makes the title larger in
  maia, lyra, mira, luma and rhea.
- Tabs: the tab list is as wide as its labels instead of filling the row, and
  the active tab shows a raised pill with a soft shadow. Left, Right, Home and
  End move the selection, and `.enabled(false)` draws the tabs at half opacity.
  A mouse click selects a tab without drawing the keyboard focus ring.
- Tooltips are inverted as in current shadcn: a foreground-coloured bubble
  with background-coloured text instead of the primary colour, with a small
  rounded arrow pointing at the trigger. Text wraps at 320 px.
- Popovers draw a thin outline ring instead of a border and a softer shadow,
  with padding and corners from the style. The default width is 288 px.
- Selects: the trigger has a chevron and is as wide as its widest option
  instead of the full field width, and the list has a thin outline ring and a
  check mark on the chosen row. The list takes Up, Down, Home, End, Enter, Esc
  and type-ahead keys until keyboard focus moves to another control.
- Screen readers get no name for a switch, checkbox or select on its own:
  name each one after its label with `.labelled_by(label.id)`, as the
  `settings` example does. A select reports its shown text as its value.
- Cards fill the available width, with padding, gaps and corners from the
  style.
- Dialogs have a thin outline ring and no shadow, a 384 px (nova) or 448 px
  (vega) wide panel, a close button that looks like a ghost icon button, and a
  lighter backdrop without blur. In nova the footer is a tinted strip reaching
  the panel edges.
- The `settings` example takes the style and palette on the command line, for
  example `cargo run --example settings -- nova light` (default `vega dark`).
  `SettingsState` has new `slider` and `region` fields.
- A `match` on a preset enum (`StyleName`, `BaseColor`, `ThemeColor`,
  `FontName`, `IconLibrary`, `MenuColor`, `MenuAccent`, `RadiusChoice`) or
  on `Role`, `TabsOrientation` or `PresetCodeError` needs a `_ =>` arm, and
  each preset enum's `ALL` is a slice (`&'static [Self]`), not an array. New
  shadcn styles, colours, fonts and icon sets can then arrive in a minor
  release.

### Removed
- `Theme::dark()` and `Theme::light()`: use `Theme::vega_dark()` /
  `Theme::vega_light()` or `Theme::new(..)`. `Theme::shadow_md()` and
  `shadow_lg()` are gone too; use `Theme::shadow(ShadowLevel)`.
- `Metrics` fields that a style now sets (control heights, paddings, gap, card
  padding, dialog and popover width, ring width), and `Palette::shadow` and
  `Palette::overlay`. Set such values on the `Style` in your theme setup
  instead.
- The new-york look; there is no compatibility style.
- `components::shared::mix_toward`, `hover_fill` and `focus_ring`: the
  components take hover and focus colours from the style.
- `components::icon::{CHECK, CHEVRON_DOWN, CLOSE, LUCIDE_SLOTS}`: use
  `icons::lucide::{CHECK, CHEVRON_DOWN, X, SLOTS}`, which also gives you every
  other Lucide icon (2141 in all).

### Fixed
- Every `Theme::apply_with_fonts` that passed the context's current fonts
  added the body font to the font list once more, so the list grew with each
  call. After such a call switched from a monospace body font to a sans one,
  code and other monospace text still showed in the old body font. Both
  are fixed.
- On a desktop with a light system theme, an app that called `Theme::apply`
  showed egui's own light look instead of the shadcn theme, and the theme
  also vanished when the desktop switched between light and dark. The theme
  now holds in both cases.
- Faded and disabled icons are evenly transparent: line ends, crossings and
  filled shapes no longer show darker spots.
- An app that called `Theme::apply` while drawing a frame crashed with
  "FontFamily::Name(\"shadcn-heading-semibold\") is not bound to any fonts"
  as soon as a window or popup showed a heading in that frame. Such a heading
  now shows in the body font for that one frame.
- An app that replaced the fonts with `ctx.set_fonts` after `Theme::apply`
  crashed with "FontFamily::Name(\"shadcn-heading-semibold\") is not bound to
  any fonts" on the next heading or the next `Theme::apply`. Headings now fall
  back to the regular text font with a log warning, and a later
  `Theme::apply` adds the theme's fonts back and keeps the app's own.
- Screen readers announced a standalone icon by its internal name ("mic",
  "power") and ignored a label attached with `labelled_by`. An `IconView` now
  has no name of its own; name it with `.labelled_by(label.id)`.
- In a `layout::row`, items placed before a taller item, such as a label
  before a large button, sat about 2 px above the row's centre. They are now
  centred. A row shrinks back when its tallest item goes, except a row that
  holds a vertical separator or a scroll area, which keeps its tallest height.

## 0.3.2 - 2026-10-09

### Changed
- The skill, the gotchas and the registry README told you to call
  `Theme::apply` every frame. They now say to call it once, right after the
  egui context is created (for eframe, in the `run_native` app creator), and
  again only when the theme changes. Re-applying every frame silently undid
  any other code's style changes, so such bugs never showed.
- The settings example applies the theme in the eframe app creator instead
  of on every frame.

## 0.3.1 - 2026-10-09

### Fixed
- Ghost and Outline buttons kept their normal text colour on hover while the
  background turned to `accent`. With a palette whose `accent` is bright,
  the label became unreadable. Hovered, they now use `accent_foreground`
  for text and icon, as shadcn does.
- `Stroke::new(2.0, …)` in the checkbox drew a `float_literal_f32_fallback`
  warning from newer Rust compilers, which will become an error.

## 0.3.0 - 2026-10-09

### Added
- Dialog, Popover and Tooltip components in the shadcn style. A dialog closes
  on Esc, a click on the dimmed backdrop, or its × button. A popover opens and
  closes when its trigger is clicked and closes when you click elsewhere.
  Their colors, shadows and widths are theme settings (`Palette.overlay`,
  `Metrics.dialog_width`, `Metrics.popover_width`).
- Icons without an image loader. The new `icongen` tool (in `tools/icongen/`)
  turns Lucide or other outline SVG icons into Rust constants, and
  `IconView` / `Button::icon` draw them in the theme's colors and sizes. A
  project includes only the icons it lists and gains no runtime dependency.
  Dots drawn as tiny lines, as in Lucide's `circle-alert`, stay visible.
- `Button::enabled(false)` greys a button out halfway toward the page
  background and stops it from reacting to clicks or taking focus, like
  shadcn's `disabled` buttons. Screen readers announce it as disabled.
- `Input::id_source("…")` gives a text field a fixed id, so code elsewhere can
  focus it or a test can find it, however many widgets come before it.
- Sizes are now part of the theme: `Theme.metrics` holds text sizes, control
  heights, paddings, the default gap, card padding, field width, icon size and
  border/ring widths. Change one value and every component follows.
- `Palette.shadow` sets the card shadow color.
- Badges are announced to screen readers.
- The skill now requires colors and text sizes to come from the theme, and
  gives a check to run over a project's own UI files before calling a screen
  done. New components must also report themselves to screen readers.
- `layout::wrap_row` lays items out in a row that wraps onto the next line when
  it runs out of width, with the same gap between items and between lines.

### Changed
- **Breaking:** code that builds a `Theme` or `Palette` field by field must add
  `metrics` (use `Metrics::default()`) and `shadow`. Projects using
  `Theme::light()`/`dark()` are unaffected.
- The destructive badge's text uses the `destructive_foreground` color instead
  of pure white.
- The skill's advice on animations no longer contradicts itself: a fade timed
  by hand vanishes instead of fading unless it repaints while it runs.
- A focused text field's border now turns the `ring` colour, like shadcn's
  inputs, instead of staying the plain `border` colour under the focus ring.

## 0.2.1 - 2026-10-01

### Added
- **New `references/cpu-rendering.md`** for apps that drive egui themselves and
  rasterize without a GPU (softbuffer): what to change when one keystroke pins a
  CPU core, a new screen shows up only after the mouse moves, or toggles animate
  in visible steps. It also covers `is_pointer_over_egui()` reporting `true`
  everywhere under a `CentralPanel`, and the Wayland connect segfault from
  `egui-winit`'s default clipboard feature. The skill now triggers on these
  symptoms too.

## 0.2.0 - 2026-06-14

### Changed
- **Slimmed the runtime dependency surface to just `egui` + `egui_extras`.**
  `egui_extras` now uses `default-features = false` (it only needs
  `StripBuilder`/`Size`); the previous `all_loaders` feature pulled `image`,
  `resvg`/`usvg`, and `ehttp` into every consumer for no reason. `eframe`,
  `egui_kittest`, and `wgpu` are dev-only — they never reach a shipped binary.
- **Migrated to the non-deprecated egui/eframe 0.34 `&mut Ui` model.**
  `reference::settings_ui` now takes `&mut egui::Ui` (uses
  `CentralPanel::show_inside`); the example uses `eframe::run_ui_native`; the
  snapshot harness uses `Harness::builder().build_ui`. All `#[allow(deprecated)]`
  removed. **Breaking:** `settings_ui(ctx, …)` → `settings_ui(ui, …)`.
- **Reworked `SKILL.md`** into two clearly separated parts — *Using the
  components* vs *Porting a new component* — and added a **dependency-discipline
  standard** (default: add no runtime dep; heavy crates like eframe/image/wgpu
  stay dev-only; ask before adding one). README and plugin manifests reframed as
  backend-agnostic (plain egui widgets; no eframe/wgpu coupling).

### Fixed
- **Vertical text centering** in buttons, inputs, badges, and tabs. Oxanium's
  ascent reserves more empty space above the cap than below the baseline, so
  egui's row-box centering left single-line text ~2.5 px too high. Corrected
  globally with `FontTweak { y_offset_factor: 0.18 }` on all three font weights.

### Added
- **Component gallery.** `reference::settings_ui` is now a three-tab screen
  (Account / Notifications / Components) that exercises every ported component:
  Button (all variants + sizes), Input (incl. password), Select, Label, Switch,
  Checkbox, Badge (all variants), Card, Tabs, Separator.
- Snapshot coverage for all three tabs; refreshed README screenshots and added a
  component-gallery shot.

## 0.1.0 - 2026-06-13

### Added
- Initial release: shadcn-v4 (new-york / OKLCH) design tokens and theme for egui,
  a flexbox-substitute layout layer (`StripBuilder` helpers), and themed
  components (Button, Input, Label, Card, Tabs, Switch, Checkbox, Select,
  Separator, Badge).
- Layout-first `SKILL.md` workflow with reference tables (token / layout /
  component maps) and a headless `egui_kittest` render-verification loop.
- Reference settings-form-with-tabs screen + snapshot eval; Claude Code plugin
  manifest and marketplace listing.
