//! Command palette (standard/full).
//!
//! [`Palette`] owns the open state and gpui-kit's `Command` interaction state.
//! The entries are supplied by `app.rs` from the global action registry, so
//! labels, icons, key hints (read from the active keymap) and the dispatched
//! actions all come from that single table. The palette filters by label and
//! keywords, navigates with the arrow keys and runs the selected action with
//! Enter or a click.

use gpui_kit::component::Icon;
use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::prelude::*;
use gpui_kit::{Action, AnyElement, App, Entity, TestSupportExt as _, Window, div, px};

/// One executable command shown in the palette.
pub struct PaletteEntry {
    /// Stable action identifier, also matched by the search query.
    pub id: &'static str,
    /// Short label shown in the row.
    pub label: &'static str,
    /// Sentence describing the action; searched as a keyword.
    pub sentence: &'static str,
    /// Lucide icon name, resolved to `icons/<name>.svg`.
    pub icon: &'static str,
    /// Action dispatched when the row is confirmed.
    pub action: Box<dyn Action>,
}

impl PaletteEntry {
    /// Builds a palette entry for an action.
    #[must_use]
    pub fn new(
        id: &'static str,
        label: &'static str,
        sentence: &'static str,
        icon: &'static str,
        action: Box<dyn Action>,
    ) -> Self {
        Self {
            id,
            label,
            sentence,
            icon,
            action,
        }
    }
}

/// Labels shown in the palette, supplied by `app.rs` from i18n.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteLabels {
    /// Input placeholder.
    pub placeholder: &'static str,
    /// Accessible label of the palette.
    pub aria_label: &'static str,
    /// Shown when no command matches the query.
    pub empty: &'static str,
}

/// Open state and GPUI state of the command palette.
pub struct Palette {
    open: bool,
    state: Entity<CommandState>,
}

impl Palette {
    /// Creates a closed palette. Call once while building the root view.
    #[must_use]
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        Self { open: false, state }
    }

    /// Returns whether the palette is currently shown.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the palette with an empty query and focuses its input.
    pub fn open(&mut self, window: &mut Window, cx: &mut App) {
        self.open = true;
        self.state.update(cx, |state, cx| {
            state.set_query("", window, cx);
            state.focus(window, cx);
        });
    }

    /// Hides the palette. Focus restoration belongs to the caller.
    pub fn close(&mut self) {
        self.open = false;
    }

    /// Renders the overlay when the palette is open, or `None` when closed.
    ///
    /// `on_confirm` and `on_cancel` run after the palette has dispatched its
    /// action (confirm) or been dismissed (cancel), so the caller can hide the
    /// overlay and restore focus.
    #[must_use]
    pub fn render<F, C>(
        &self,
        entries: Vec<PaletteEntry>,
        labels: &PaletteLabels,
        on_confirm: F,
        on_cancel: C,
    ) -> Option<AnyElement>
    where
        F: Fn(&mut Window, &mut App) + 'static,
        C: Fn(&mut Window, &mut App) + 'static,
    {
        if !self.open {
            return None;
        }
        let empty_text = labels.empty;
        let items = entries.into_iter().map(|entry| {
            CommandItem::new()
                .label(entry.label)
                .icon(Icon::default().path(format!("icons/{}.svg", entry.icon)))
                .keywords([entry.id, entry.sentence])
                .action(entry.action)
        });
        Some(
            div()
                .id("palette-overlay")
                .test_support()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_start()
                .justify_center()
                .pt(px(72.))
                .occlude()
                .child(
                    div().id("palette").test_support().w(px(520.)).child(
                        Command::new(&self.state)
                            .placeholder(labels.placeholder)
                            .aria_label(labels.aria_label)
                            .accessibility_id("command-palette")
                            .max_h(px(360.))
                            .items(items)
                            .empty(move |_, _, _| {
                                div()
                                    .id("palette-empty")
                                    .test_support()
                                    .px_4()
                                    .py_3()
                                    .child(empty_text)
                            })
                            .on_confirm(move |_, window, cx| on_confirm(window, cx))
                            .on_cancel(move |window, cx| on_cancel(window, cx)),
                    ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn palette_starts_closed_and_tracks_open_state(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let vcx = cx.add_empty_window();
        let mut palette = vcx.update(Palette::new);
        assert!(!palette.is_open());
        vcx.update(|window, cx| palette.open(window, cx));
        assert!(palette.is_open());
        palette.close();
        assert!(!palette.is_open());
    }
}
