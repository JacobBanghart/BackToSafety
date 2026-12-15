//! Pieces of view every nijii screen uses (at d494e28, the native app's android/app/.../ui/: ScreenHeader, AppCard,
//! ListItem). Read by `screen!` and the ferrotwin CLI; this expands to nothing.

ferrotwin::components! {
    // ScreenHeader (Material 3's TopAppBar, as the native apps): 64 tall, the back arrow a 48 target
    // 8 from the edge, the title left-aligned 4 after it, anything on the right md from the edge.
    // The screen has a `back` action.
    component ScreenHeader(heading, tag, back_tag) {
        Row(gap: 0, height: 64, padding_start: sm, padding_end: md) {
            BackArrow(tag: back_tag)
            // The title is as wide as its words (as native's top bar title), in a row taking the rest.
            Row(gap: 0, margin_start: xs, fill: true) {
                Text(heading, style: title, color: text, lines: 1, id: tag)
            }
        }
    }

    // The header's back control: a 48 target with the arrow at 24 in ink, read as "Back".
    component BackArrow(tag?) {
        Row(gap: 0, justify: center, frame: 48, action: back, id: tag, label: t("common:back"), fill: false) {
            Icon("chevron.left", size: 24, color: text, decorative: true)
        }
    }

    // A section title with its icon (SectionHeader in Settings).
    component SectionHeader(symbol, symbol_color, heading) {
        Row(gap: sm, margin_bottom: sm) {
            Icon(symbol, size: 20, color: symbol_color, decorative: true)
            Text(heading, style: subtitle, color: text)
        }
    }

    // ListItem: a caption over a body value, sm above and below, a 1 dp rule under it.
    component ListItem(heading, value) {
        Column(padding_top: sm) {
            Text(heading, style: caption, color: text_secondary, margin_bottom: xxs)
            Text(value, color: text, margin_bottom: sm)
            Divider(color: border)
        }
    }

    // A tappable ListItem, with test IDs on the row and its value.
    component TappableListItem(heading, value, tag, value_tag, tap) {
        Column(action: tap, id: tag, padding_top: sm, fill: true) {
            Text(heading, style: caption, color: text_secondary, margin_bottom: xxs)
            Text(value, color: text, id: value_tag, margin_bottom: sm)
            Divider(color: border)
        }
    }

    // The 44 dp colored circles with a white icon (Contacts' call and edit).
    component CircleAction(symbol, tone, tap, tag, heading) {
        Icon(symbol, size: 16, label: heading, action: tap, id: tag, frame: 44, radius: round,
             background: tone)
    }

    // OnboardingStepHeader: the back arrow's 48, the step dots (the current one 24 wide; done and
    // current in primary) centered, a balancing 48; xxl below. Each dot is a width and a color.
    component StepHeader(w1, c1, w2, c2, w3, c3, w4, c4) {
        Row(gap: 0, padding_end: 48, margin_bottom: xxl) {
            BackArrow()
            Row(gap: sm, justify: center) {
                Box(width: w1, height: 8, radius: radius_sm, background: c1)
                Box(width: w2, height: 8, radius: radius_sm, background: c2)
                Box(width: w3, height: 8, radius: radius_sm, background: c3)
                Box(width: w4, height: 8, radius: radius_sm, background: c4)
            }
        }
    }

    // OnboardingScaffold: a step scrolls (xl at the sides, 20 on top) under its dots and heading
    // (title, sm below); its footer (lg around, md between) stays put under it.
    component OnboardingStep(heading, dots, footer) {
        Column(background: background) {
            Scroll(gap: 0, padding_x: xl, padding_y: 0, background: background, padding_top: 20, padding_bottom: 20) {
                dots
                Text(heading, style: title, color: text, margin_bottom: sm)
                children
            }
            Column(gap: md, padding: lg) { footer }
        }
    }

    // A labeled input group: the bold label, sm, then the field.
    component Labeled(heading) {
        Column(gap: sm, fill: true) {
            Text(heading, style: body_bold, color: text)
            children
        }
    }

    // The onboarding text input (AppInput): 48 tall, 1 point border, radius lg, lg inside, 18/22
    // text.
    component Input(value, hint, tag) {
        TextField(value, placeholder: hint, id: tag, style: input, background: input_background,
                  border: input_border, radius: radius_lg, height: 48, padding_x: lg, capitalize: words)
    }

    // The smaller onboarding input (Appearance, Contact): 16/20 text.
    component SmallInput(value, hint, tag, keyboard?, capitalize?, on_change?) {
        TextField(value, placeholder: hint, id: tag, style: input_small, background: input_background,
                  border: input_border, radius: radius_lg, height: 48, padding_x: lg, keyboard: keyboard,
                  capitalize: capitalize, on_change: on_change)
    }

    // PrimaryButton: the filled call to action, radius lg, 48 at least, md above and below. Not
    // ready yet (`ready` false): the pale primary with primary ink, which still reads at 4.5:1 in
    // both themes; the screen's action decides whether a tap then does anything.
    component PrimaryButton(words, tag, tap, ready) {
        Text(words, style: button, color: if ready { on_primary } else { primary_text }, action: tap, id: tag,
             radius: radius_lg, background: if ready { primary } else { primary_light }, padding_x: 0,
             padding_y: md, align: center, fill: true)
    }

    // SkipButton: a quiet text button, still legible (text_secondary), 48 tall.
    component SkipButton(words, tag, tap) {
        Row(gap: 0, justify: center, action: tap, id: tag, height: 48) {
            Text(words, color: text_secondary)
        }
    }

    // A form's header: ScreenHeader with HeaderSaveButton on the right, a 48 target holding a
    // 72 by 40 (at least) primary button. `can_save` false (saving, nothing loaded) disables it,
    // which also draws it at half, near the native apps' pale primary.
    component SaveHeader(heading, tag, back_tag, save_words, save_tag, save, can_save?) {
        Row(gap: 0, height: 64, padding_start: sm, padding_end: lg) {
            BackArrow(tag: back_tag)
            // The title is as wide as its words (as native's top bar title), in a row taking the rest.
            Row(gap: 0, margin_start: xs, fill: true) {
                Text(heading, style: title, color: text, lines: 1, id: tag)
            }
            Row(gap: 0, justify: center, action: save, enabled: can_save, id: save_tag, height: 48, fill: false) {
                Row(gap: 0, justify: center, radius: radius_lg, background: primary, padding_x: lg, padding_y: sm,
                    min_width: 72, fill: false) {
                    Text(save_words, style: body_bold, color: on_primary, lines: 1)
                }
            }
        }
    }

    // FormTextInput: a bold label, xs, a 48 field (radius lg, 1 point border), md below.
    component FormField(heading, value, hint, tag, keyboard?, capitalize?, on_change?) {
        Column(padding_bottom: md) {
            Text(heading, style: body_bold, color: text, margin_bottom: xs)
            TextField(value, placeholder: hint, id: tag, background: input_background, border: input_border,
                      radius: radius_lg, padding_x: 13, height: 48, capitalize: capitalize, keyboard: keyboard,
                      on_change: on_change)
        }
    }

    // A FormTextInput text area (80 tall at least).
    component FormArea(heading, value, hint, tag) {
        Column(padding_bottom: md) {
            Text(heading, style: body_bold, color: text, margin_bottom: xs)
            TextField(value, placeholder: hint, id: tag, background: input_background, border: input_border,
                      radius: radius_lg, padding_x: 13, lines: 4, capitalize: sentences)
        }
    }

    // OptionChip: an icon, a caption (500; 700 chosen) and a check mark in a bordered chip, 48 at
    // least. Chosen is said three ways: the fill, the ink on it and the check (its space kept
    // when not chosen, so the label wraps the same), and to screen readers as checked.
    component Chip(symbol, words, tag, chosen, tap) {
        Row(gap: 6, action: tap, id: tag, checked: chosen, radius: radius_lg,
            background: if chosen { primary } else { input_background },
            border: if chosen { primary } else { input_border }, padding_x: md, padding_y: 14) {
            Icon(symbol, size: 16, color: if chosen { on_primary } else { icon }, decorative: true)
            Text(words, style: caption, weight: if chosen { bold } else { medium },
                 color: if chosen { on_primary } else { text }, fill: true)
            Icon("checkmark", size: 16, color: on_primary, decorative: true, opacity: if chosen { 1 } else { 0 })
        }
    }

    // The form's on/off switch, drawn as Material 3's: a 52 by 32 track, primary with a 24 white
    // knob when on, outlined with a 16 knob when off. The row around it is the control.
    component Switch(on) {
        Row(gap: 0, width: 52, height: 32, radius: round, background: if on { primary } else { option_bg },
            border: if on { primary } else { icon }, border_width: 2, padding_x: 4) {
            Box(frame: if on { 24 } else { 16 }, radius: round, background: if on { on_primary } else { icon },
                margin_start: if on { 20 } else { 4 }, padding: 0)
        }
    }

    // FormDeleteButton: the outlined destructive button at the end of an edit form.
    component DeleteButton(words, tag, tap) {
        Row(gap: xs, justify: center, action: tap, id: tag, radius: radius_lg, background: clear, border: error,
            padding_x: md, height: 48, margin_top: md) {
            Icon("trash", size: 14, color: error, decorative: true)
            Text(words, style: body_bold, color: error)
        }
    }
}

/// Whether `text` is the catalog's message `key` in one of its languages. Tests compare words with
/// this, not with English: the language is the process's, and Settings' tests switch it.
#[cfg(test)]
pub(crate) fn says(text: &str, key: &str) -> bool {
    let catalog = crate::CATALOG;
    catalog.locales().into_iter().any(|locale| catalog.entries(locale).any(|(k, v)| k == key && v == text))
}
