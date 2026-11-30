//! The outbox strip: the bottom-left stack of dark chips for messages that have not left yet (port of
//! the `outbox.map(..)` block of `App.tsx`). A message inside its undo window reads
//! `"Subject" — sending in 7s` with an **Undo** link that cancels it and reopens it in a composer; a
//! message past that window shows its state (`pending` / `sending` / `failed`) and the last error, and a
//! failed one offers **Retry** and **Discard**. Rows for other accounts are never loaded, so the strip is
//! always the active account's.

use gn_core::{OutboxRow, OutboxState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::host::ComposeHost;
use crate::i18n::{t, t_args};
use crate::icon_data as ic;
use crate::theme::{Palette, u};
use crate::views::widgets::icon;

const CHIP_TEXT: u32 = 0xe8eaed;
const LINK: u32 = 0xa8c7fa;

/// Whole seconds left in the undo window (never negative).
pub fn seconds_left(next_attempt_at: i64, now: i64) -> i64 {
    ((next_attempt_at - now).max(0) + 999) / 1000
}

/// The localised name of a non-countdown state.
fn state_text(state: OutboxState) -> String {
    match state {
        OutboxState::Pending => t("outbox.statePending"),
        OutboxState::Sending => t("outbox.stateSending"),
        OutboxState::Failed | OutboxState::Sent => t("outbox.stateFailed"),
    }
}

fn subject_of(row: &OutboxRow) -> String {
    if row.payload.subject.trim().is_empty() { t("common.noSubject") } else { row.payload.subject.clone() }
}

fn chip(p: Palette) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(u(6.0))
        .px(u(20.0))
        .py(u(14.0))
        .max_w(u(520.0))
        .rounded(u(8.0))
        .bg(p.toast_bg)
        .text_size(u(14.0))
        .text_color(rgb(CHIP_TEXT))
        .shadow_lg()
        .occlude()
        .when(p.dark, |d| d.border_1().border_color(p.hairline_strong))
}

fn link(id: SharedString, label: String) -> Stateful<Div> {
    div().id(id).flex_none().cursor_pointer().text_color(rgb(LINK)).hover(|s| s.text_decoration_1()).child(label)
}

impl ComposeHost {
    /// The strip, or `None` when nothing is waiting.
    pub(super) fn render_outbox(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows: Vec<&OutboxRow> = self.outbox.iter().collect();
        if rows.is_empty() {
            return None;
        }
        let chips: Vec<AnyElement> = rows
            .into_iter()
            .map(|row| {
                let (account, id) = (row.account_id, row.id);
                let counting = row.state == OutboxState::Pending && row.next_attempt_at > self.now;
                if counting {
                    let seconds = seconds_left(row.next_attempt_at, self.now).to_string();
                    return chip(p)
                        .child(icon(ic::CLOCK, 14.0).text_color(rgb(CHIP_TEXT)))
                        .child(div().min_w_0().truncate().child(t_args("outbox.sendingIn", &[("subject", &subject_of(row)), ("seconds", &seconds)])))
                        .child(link(SharedString::from(format!("outbox-undo-{id}")), t("outbox.undo")).on_click(cx.listener(move |this, _, _, cx| this.cancel_outbox(account, id, cx))))
                        .into_any_element();
                }
                let failed = row.state == OutboxState::Failed;
                let mut line = t_args("outbox.stateLine", &[("subject", &subject_of(row)), ("state", &state_text(row.state))]);
                if let Some(err) = &row.last_error {
                    line.push_str(&format!(" ({err})"));
                }
                chip(p)
                    .child(icon(if failed { ic::WARNING } else { ic::CLOCK }, 14.0).text_color(rgb(CHIP_TEXT)))
                    .child(div().min_w_0().child(line))
                    .when(failed, |d| {
                        d.child(link(SharedString::from(format!("outbox-retry-{id}")), t("outbox.retry")).on_click(cx.listener(move |this, _, _, cx| this.retry_outbox(account, id, cx))))
                            .child(link(SharedString::from(format!("outbox-discard-{id}")), t("outbox.discard")).on_click(cx.listener(move |this, _, _, cx| this.discard_outbox(account, id, cx))))
                    })
                    .into_any_element()
            })
            .collect();
        Some(div().absolute().left(u(24.0)).bottom(self.strip_bottom(cx)).flex().flex_col().gap(u(8.0)).children(chips).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::seconds_left;

    #[test]
    fn countdown_rounds_up_and_never_goes_negative() {
        assert_eq!(seconds_left(10_000, 3_000), 7);
        assert_eq!(seconds_left(10_000, 9_001), 1);
        assert_eq!(seconds_left(10_000, 10_000), 0);
        assert_eq!(seconds_left(10_000, 12_000), 0);
    }
}
