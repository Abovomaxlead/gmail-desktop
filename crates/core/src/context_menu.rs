//! Generic, framework-agnostic context-menu data model and helpers. Defines the
//! `MenuEntry` shape (action, checkbox, submenu, separator, header) shared by
//! every context-menu builder (labels, threads), plus pure helpers for
//! viewport-clamped positioning and keyboard navigation between selectable
//! rows. Rendering lives in the UI crate; each selectable entry carries a typed
//! action payload `A` instead of a callback.

use crate::translate::I18nText;

#[derive(Debug, Clone, PartialEq)]
pub enum MenuEntry<A> {
    Action { id: String, label: I18nText, disabled: bool, danger: bool, action: A },
    Check { id: String, label: I18nText, checked: bool, swatch: Option<String>, disabled: bool, action: A },
    Submenu { id: String, label: I18nText, disabled: bool, items: Vec<MenuEntry<A>> },
    Separator,
    /// A section header row that is rendered but never focusable/selectable;
    /// groups radio-style items ("In label list", "In message list").
    Header { id: String, label: I18nText },
}

impl<A> MenuEntry<A> {
    pub fn action(id: impl Into<String>, label: I18nText, action: A) -> Self {
        Self::Action { id: id.into(), label, disabled: false, danger: false, action }
    }

    pub fn danger(id: impl Into<String>, label: I18nText, action: A) -> Self {
        Self::Action { id: id.into(), label, disabled: false, danger: true, action }
    }

    pub fn check(id: impl Into<String>, label: I18nText, checked: bool, action: A) -> Self {
        Self::Check { id: id.into(), label, checked, swatch: None, disabled: false, action }
    }

    pub fn submenu(id: impl Into<String>, label: I18nText, items: Vec<MenuEntry<A>>) -> Self {
        Self::Submenu { id: id.into(), label, disabled: false, items }
    }

    pub fn header(id: impl Into<String>, label: I18nText) -> Self {
        Self::Header { id: id.into(), label }
    }

    /// The entry's id; `None` for a separator.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Action { id, .. } | Self::Check { id, .. } | Self::Submenu { id, .. } | Self::Header { id, .. } => Some(id),
            Self::Separator => None,
        }
    }

    pub fn label(&self) -> Option<&I18nText> {
        match self {
            Self::Action { label, .. } | Self::Check { label, .. } | Self::Submenu { label, .. } | Self::Header { label, .. } => {
                Some(label)
            }
            Self::Separator => None,
        }
    }

    fn is_selectable(&self) -> bool {
        match self {
            Self::Action { disabled, .. } | Self::Check { disabled, .. } | Self::Submenu { disabled, .. } => !disabled,
            Self::Separator | Self::Header { .. } => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuPosition {
    pub left: f32,
    pub top: f32,
}

/// Clamp a menu to the viewport: open at the cursor, flip when it would overflow.
pub fn flip_menu_position(cursor_x: f32, cursor_y: f32, menu_w: f32, menu_h: f32, view_w: f32, view_h: f32) -> MenuPosition {
    let mut left = cursor_x;
    let mut top = cursor_y;
    if left + menu_w > view_w {
        left = cursor_x - menu_w;
    }
    if top + menu_h > view_h {
        top = cursor_y - menu_h;
    }
    MenuPosition { left: left.max(0.0), top: top.max(0.0) }
}

/// Indices of the rows keyboard navigation may land on (skips separators,
/// headers and disabled rows).
pub fn selectable_indices<A>(items: &[MenuEntry<A>]) -> Vec<usize> {
    items.iter().enumerate().filter(|(_, it)| it.is_selectable()).map(|(i, _)| i).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuNavKey {
    ArrowDown,
    ArrowUp,
    Home,
    End,
}

/// Move the active index across selectable rows, wrapping at both ends.
/// `active` is the current row index (or `None` when nothing is active);
/// returns `None` when there is no selectable row at all.
pub fn menu_nav<A>(items: &[MenuEntry<A>], active: Option<usize>, key: MenuNavKey) -> Option<usize> {
    let sel = selectable_indices(items);
    let (first, last) = (*sel.first()?, *sel.last()?);
    let pos = active.and_then(|a| sel.iter().position(|&i| i == a));
    Some(match key {
        MenuNavKey::Home => first,
        MenuNavKey::End => last,
        MenuNavKey::ArrowDown => match pos {
            Some(p) if p + 1 < sel.len() => sel[p + 1],
            _ => first,
        },
        MenuNavKey::ArrowUp => match pos {
            Some(p) if p > 0 => sel[p - 1],
            _ => last,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<MenuEntry<()>> {
        vec![
            MenuEntry::action("a", I18nText::text("A"), ()),
            MenuEntry::Separator,
            MenuEntry::action("b", I18nText::text("B"), ()),
            MenuEntry::submenu("c", I18nText::text("C"), vec![]),
        ]
    }

    #[test]
    fn lists_only_selectable_indices() {
        assert_eq!(selectable_indices(&items()), [0, 2, 3]);
    }

    #[test]
    fn skips_headers_and_disabled_rows() {
        let mut it = items();
        it.insert(0, MenuEntry::header("h", I18nText::text("H")));
        it.push(MenuEntry::Action { id: "d".into(), label: I18nText::text("D"), disabled: true, danger: false, action: () });
        assert_eq!(selectable_indices(&it), [1, 3, 4]);
    }

    #[test]
    fn arrow_down_moves_to_next_selectable_skipping_separators() {
        assert_eq!(menu_nav(&items(), Some(0), MenuNavKey::ArrowDown), Some(2));
    }

    #[test]
    fn arrow_down_wraps_from_last_to_first() {
        assert_eq!(menu_nav(&items(), Some(3), MenuNavKey::ArrowDown), Some(0));
    }

    #[test]
    fn arrow_up_wraps_from_first_to_last() {
        assert_eq!(menu_nav(&items(), Some(0), MenuNavKey::ArrowUp), Some(3));
    }

    #[test]
    fn home_and_end_jump_to_first_and_last() {
        assert_eq!(menu_nav(&items(), Some(2), MenuNavKey::Home), Some(0));
        assert_eq!(menu_nav(&items(), Some(0), MenuNavKey::End), Some(3));
    }

    #[test]
    fn from_no_active_selection_arrow_down_selects_first() {
        assert_eq!(menu_nav(&items(), None, MenuNavKey::ArrowDown), Some(0));
        assert_eq!(menu_nav(&items(), None, MenuNavKey::ArrowUp), Some(3));
    }

    #[test]
    fn nothing_selectable_yields_none() {
        let it: Vec<MenuEntry<()>> = vec![MenuEntry::Separator];
        assert_eq!(menu_nav(&it, None, MenuNavKey::ArrowDown), None);
    }

    fn pos(x: f32, y: f32, w: f32, h: f32, vw: f32, vh: f32) -> (f32, f32) {
        let p = flip_menu_position(x, y, w, h, vw, vh);
        (p.left, p.top)
    }

    #[test]
    fn opens_at_the_cursor_when_it_fits() {
        assert_eq!(pos(100.0, 100.0, 200.0, 300.0, 1000.0, 800.0), (100.0, 100.0));
    }

    #[test]
    fn flips_left_when_overflowing_the_right_edge() {
        assert_eq!(pos(900.0, 100.0, 200.0, 300.0, 1000.0, 800.0), (700.0, 100.0));
    }

    #[test]
    fn flips_up_when_overflowing_the_bottom_edge() {
        assert_eq!(pos(100.0, 700.0, 200.0, 300.0, 1000.0, 800.0), (100.0, 400.0));
    }

    #[test]
    fn never_positions_above_or_left_of_zero() {
        assert_eq!(pos(10.0, 10.0, 200.0, 300.0, 100.0, 100.0), (0.0, 0.0));
    }
}
