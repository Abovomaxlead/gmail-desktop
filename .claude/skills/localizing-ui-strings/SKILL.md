---
name: localizing-ui-strings
description: Use when adding or changing anything the user can read in this app — new views, settings rows, toasts, buttons, empty states, tooltips, placeholders, confirm dialogs, error messages, or helpers in gn-core that build display text. Especially when creating a NEW file, where no surrounding i18n pattern reminds you.
---

# Localizing UI Strings

## Overview

Every user-visible string lives in `crates/app/src/i18n_en.rs` AND `i18n_nl.rs`, keyed by a dotted name. Views and helpers never contain hardcoded display text — not in `.child("…")`, not in `format!`, not in tooltips or placeholders.

**A string is user-facing if a user could ever read it.** That includes tooltips, input placeholders, window titles of dialogs, and text composed inside pure functions.

## Quick reference

| Context | Pattern |
|---|---|
| GPUI view in `crates/app` | `use crate::i18n::{t, t_args};` → `t("section.key")` |
| Placeholders | `("account.unread", "{count} unread")` → `t_args("account.unread", &[("count", &n.to_string())])` |
| Singular/plural | Two keys: `reader.attachmentOne` / `reader.attachmentMany` — pick in code |
| Pure helper in `gn-core` | Return the i18n key (or `gn_core::translate::I18nText`), or take a `Translate` callback; `gn-core` never depends on the app's tables |
| Text built before settings load (e.g. an `InputState` placeholder) | Re-apply it when the language changes; `t` reads the current language at call time |

## Rules

- Add every key to **both** tables. The app's i18n parity test fails when the key sets or `{placeholder}` names drift — never satisfy it with a copied English value; write real Dutch.
- Key naming: `section.thing`, placed with its section neighbours in both files, same position.
- Dutch register: informal "je", natural phrasing, Gmail's own Dutch terminology — read neighbouring `i18n_nl.rs` entries first.
- Never translate: brand names (Gmail, Chat, Meet), email addresses, `name@example.com`-style placeholders.
- Machine output (API/server error strings) is interpolated into a localised template (`t_args("toast.sendFailed", &[("error", &e)])`), never translated itself.
- Numbers + units the user reads are user-facing text: the *sentence* is a key with placeholders; only the unit formatting may stay in code.

## Common mistakes

- **Fresh file, hardcoded strings.** New view copied visual style from a neighbour but hardcoded the heading and tooltip. New file ≠ exempt file.
- **Pure helper composing English.** A `gn-core` formatter returning `format!("{used} of {total} used")` is untranslatable — return a key with variables instead.
- **Tooltips / placeholders skipped.** They are read by users in their language too.
