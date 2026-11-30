---
name: localizing-ui-strings
description: Use when adding or changing anything the user can read in this app — new components, settings rows, toasts, buttons, empty states, aria-labels, tooltips, confirm dialogs, error messages, or helpers in lib/ or shared/ that build display text. Especially when creating a NEW file, where no surrounding i18n pattern reminds you.
---

# Localizing UI Strings

## Overview

Every user-visible string lives in `src/renderer/src/i18n/en.ts` AND `nl.ts`, keyed by a dotted name. Components and helpers never contain hardcoded display text — not in JSX, not in template literals, not in aria-labels.

**A string is user-facing if a user could ever read it.** That includes aria-labels, `title=` tooltips, placeholder text, and text composed inside pure functions.

## Quick reference

| Context | Pattern |
|---|---|
| React component | `import { useT } from '<relative>/i18n'` → `const t = useT()` → `t('section.key')` |
| Pure function in `lib/` or `shared/` | Take `t: TFunction` as the last parameter; caller threads it in. `shared/` must not import renderer modules — `TFunction` is deliberately plain-string keyed (`import type { TFunction } from '../i18n'` in lib; declare the same shape locally in shared/) |
| Placeholders | `'account.unread': '{count} unread'` → `t('account.unread', { count })` |
| Singular/plural | Two keys: `reader.attachmentOne` / `reader.attachmentMany` — pick in code |
| Tests of `t`-taking helpers | `import { t } from '../src/renderer/src/i18n'` (locale defaults to `'en'`); assert the exact English strings |
| Module scope / non-React | `import { t } from '<relative>/i18n'` (non-reactive translator) |

## Rules

- Add every key to **both** `en.ts` and `nl.ts`. `nl` is typed `Record<keyof typeof en, string>`, so typecheck fails on drift — never silence that with a placeholder English value; write real Dutch.
- Key naming: `section.thing` (e.g. `storage.heading`, `storage.attachNote`), placed under the matching `// --- section ---` comment block in both files, same position.
- Dutch register: informal "je", natural phrasing, Gmail's own Dutch terminology — read neighboring nl.ts entries first.
- Never translate: brand names (Gmail, Chat, Meet), email addresses, `name@example.com`-style placeholders.
- Machine output (API/server error strings) is interpolated into a localized template (`t('toast.sendFailed', { error })`), never translated itself.
- Numbers + units the user reads (e.g. "4.2 GB of 15 GB used") are user-facing text: the *sentence* is a key with placeholders (`'{used} of {total} used'`); only the unit formatting may stay in code.

## Common mistakes (all seen in real baseline runs)

- **Fresh file, hardcoded strings.** New components copied visual style from `primitives.tsx` but hardcoded the heading, note text, and aria-label. New file ≠ exempt file.
- **Pure helper composing English.** A `lib/` formatter returned `` `${used} of ${total} used` `` with no `t` parameter — untranslatable without a rewrite. Thread `TFunction` from the start.
- **aria-label / `title=` skipped.** Screen-reader users get the locale too. (Decorative icons stay `aria-hidden` — those need no key.)
- **Shadowing the translator.** Don't name a local variable or map callback `t` in a component that holds the translator.
