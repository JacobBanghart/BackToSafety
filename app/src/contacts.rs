//! Contacts (at d494e28, the native app's android/app/.../contacts/ContactsScreen.kt): the emergency contacts in priority
//! order (long-press and drag to reorder), the add/edit form, and import from the address book.

use nijii_core::store::ContactEntity;
use serde_json::json;

use nijii_core::alerts::DialTarget;

use crate::analytics::{self, Event};
use crate::store;
use ferrotwin::t;

/// The roles a contact can have (nijii's ROLES, in its order).
pub(crate) const ROLES: [&str; 6] = ["primary_caregiver", "caregiver", "family", "neighbor", "friend", "other"];

ferrotwin::screen! {
    pub struct Contacts {
        contacts: Vec<ContactItem>,
        /// The stored rows behind `contacts`, in the same order.
        rows: Vec<ContactEntity>,
        show_form: bool,
        /// The contact being edited; none for a new one.
        editing: Option<ContactEntity>,
        form: ContactForm,
        /// The form as opened, to tell whether leaving loses edits.
        opened_as: ContactForm,
        /// The phone picker is up: Import says "Importing..." and takes no second tap.
        importing: bool,
    }

    /// The add/edit form.
    struct ContactForm {
        name: String,
        phone: String,
        relationship: String,
        address: String,
        role: String,
        notify: bool,
        notes: String,
    }

    /// One row, with its test IDs (contacts-item-<index>-…), as nijii's Maestro flows find them.
    pub struct ContactItem {
        pub name: String,
        pub detail: String,
        pub alert: bool,
        pub address: String,
        /// First or last in the order: no Move up, or no Move down.
        pub first: bool,
        pub last: bool,
    }

    impl Contacts {
        fn appeared(&mut self) {
            self.reload();
        }

        pub(crate) fn reload(&mut self) {
            self.rows = store().contacts().unwrap_or_default();
            self.contacts = self.rows.iter().map(item).collect();
            let count = self.contacts.len();
            for (i, contact) in self.contacts.iter_mut().enumerate() {
                contact.first = i == 0;
                contact.last = i + 1 == count;
            }
        }

        /// Move up / Move down: the reorder handle's screen-reader actions, a drag without
        /// dragging (the native apps' custom actions).
        pub(crate) fn move_up(&mut self, index: u32) {
            if index > 0 {
                self.move_contact(index, index - 1);
            }
        }

        pub(crate) fn move_down(&mut self, index: u32) {
            self.move_contact(index, index + 1);
        }

        /// Each row's (first, last), for tests.
        #[cfg(test)]
        pub(crate) fn ends(&self) -> Vec<(bool, bool)> {
            self.contacts.iter().map(|c| (c.first, c.last)).collect()
        }

        fn heading(&self) -> String {
            match (self.show_form, self.editing.is_some()) {
                (false, _) => t!("contacts:screenTitle"),
                (true, true) => t!("contacts:form.editTitle"),
                (true, false) => t!("contacts:addContact"),
            }
        }

        fn save_words(&self) -> String {
            if self.editing.is_some() { t!("common:update") } else { t!("common:add") }
        }

        /// Back: out of the form (asking first if there are edits), or off the screen.
        fn back(&mut self) {
            if !self.show_form {
                ferrotwin::navigation::back();
            } else if self.form == self.opened_as {
                self.close();
            } else {
                ferrotwin::dialog::confirm(
                    &t!("common:discardChanges"),
                    &t!("common:unsavedChanges"),
                    &t!("common:keepEditing"),
                    &t!("common:discard"),
                    true,
                    || ContactsModel::shared().update(|c| c.close()),
                );
            }
        }

        fn add(&mut self) {
            analytics::event(Event::ContactAddTapped);
            self.open(None);
        }

        fn edit(&mut self, index: u32) {
            let contact = self.rows.get(index as usize).cloned();
            if contact.is_some() {
                analytics::event(Event::ContactEditTapped);
                self.open(contact);
            }
        }

        /// A contact dragged to a new place in the priority order.
        fn move_contact(&mut self, from: u32, to: u32) {
            let (from, to) = (from as usize, to as usize);
            if from >= self.rows.len() || to >= self.rows.len() {
                return;
            }
            let mut ordered = self.rows.clone();
            let moved = ordered.remove(from);
            ordered.insert(to, moved);
            if let Err(e) = store().reorder_contacts(&ordered) {
                analytics::save_failed("contacts", "reorder", &e);
                ferrotwin::dialog::alert(&t!("common:error"), &t!("contacts:errors.reorderFailed"), &t!("common:ok"));
            }
            self.reload();
        }

        fn call(&mut self, index: u32) {
            if let Some(contact) = self.rows.get(index as usize) {
                analytics::event(Event::ContactCallTapped);
                analytics::dial(&contact.phone, DialTarget::Contact, "contacts");
            }
        }

        /// A phone number from the system's picker fills a new contact's form. The picker grants
        /// the app that one entry: no contacts permission, on either platform (de6fa54, P-26).
        fn import(&mut self) {
            if self.importing {
                return;
            }
            self.importing = true;
            ferrotwin_contacts::pick_phone(|pick| {
                ContactsModel::shared().update(|c| {
                    c.importing = false;
                    match imported(pick, &c.rows) {
                        Imported::Open { name, phone } => {
                            analytics::event(Event::ContactImported);
                            c.open(None);
                            c.form.name = name;
                            c.form.phone = phone;
                            c.opened_as = c.form.clone();
                        }
                        Imported::Refused { validation, message } => {
                            let title = if validation { t!("common:required") } else { t!("common:error") };
                            ferrotwin::dialog::alert(&title, &message, &t!("common:ok"));
                        }
                        Imported::Nothing => {}
                    }
                });
            });
        }

        fn import_words(&self) -> String {
            if self.importing { t!("contacts:importing") } else { t!("contacts:importContact") }
        }

        /// The one contact's name, for the backup-contact prompt.
        fn only_name(&self) -> String {
            self.rows.first().map(|c| c.name.clone()).unwrap_or_default()
        }

        fn open(&mut self, contact: Option<ContactEntity>) {
            let c = contact.clone().unwrap_or_else(|| ContactEntity { role: Some("family".into()), notify_on_emergency: true, ..Default::default() });
            self.form = ContactForm {
                name: c.name.clone(),
                phone: c.phone.clone(),
                relationship: c.relationship.clone().unwrap_or_default(),
                address: c.address.clone().unwrap_or_default(),
                role: c.role.clone().filter(|r| ROLES.contains(&r.as_str())).unwrap_or_else(|| "other".into()),
                notify: c.notify_on_emergency,
                notes: c.notes.clone().unwrap_or_default(),
            };
            self.editing = contact;
            self.opened_as = self.form.clone();
            self.show_form = true;
        }

        fn close(&mut self) {
            self.show_form = false;
            self.editing = None;
        }

        fn format_phone(&mut self) {
            self.form.phone = nijii_core::phone::format_phone_input(&self.form.phone);
        }

        fn save(&mut self) {
            if let Some(message) = self.missing() {
                return ferrotwin::dialog::alert(&t!("common:required"), &message, &t!("common:ok"));
            }
            let form = &self.form;
            let some = |s: &str| Some(s.to_owned()).filter(|s| !s.is_empty());
            let base = self.editing.clone().unwrap_or_default();
            let contact = ContactEntity {
                name: form.name.clone(),
                phone: form.phone.clone(),
                relationship: some(&form.relationship),
                role: Some(form.role.clone()),
                address: some(&form.address),
                notify_on_emergency: form.notify,
                notes: some(&form.notes),
                ..base
            };
            let store = store();
            let saved = if self.editing.is_some() {
                store.update_contact(&contact)
            } else {
                let next = self.rows.iter().map(|c| c.sort_order).max().map_or(0, |m| m + 1);
                store.add_contact(contact, Some(next)).map(|_| ())
            };
            drop(store);
            match saved {
                Ok(()) => {
                    analytics::track(Event::ContactSaved, json!({
                        "is_edit": self.editing.is_some(), "role": self.form.role, "notify_on_emergency": self.form.notify,
                    }));
                    self.reload();
                    self.close();
                }
                Err(e) => {
                    analytics::save_failed("contacts", "save", &e);
                    ferrotwin::dialog::alert(&t!("common:error"), &t!("contacts:errors.saveFailed"), &t!("common:ok"));
                }
            }
        }

        fn delete(&mut self) {
            let Some(contact) = self.editing.clone() else { return };
            let message = t!("contacts:deleteModal.message", name = contact.name);
            ferrotwin::dialog::confirm(
                &t!("contacts:deleteModal.title"),
                &message,
                &t!("contacts:deleteModal.cancel"),
                &t!("contacts:deleteModal.confirm"),
                true,
                move || {
                    let deleted = store().delete_contact(contact.id);
                    match &deleted {
                        Ok(()) => analytics::event(Event::ContactDeleted),
                        Err(e) => analytics::save_failed("contacts", "delete", e),
                    }
                    ContactsModel::shared().update(|c| {
                        if deleted.is_ok() {
                            c.reload();
                            c.close();
                        }
                    });
                    if deleted.is_err() {
                        ferrotwin::dialog::alert(&t!("common:error"), &t!("contacts:errors.deleteFailed"), &t!("common:ok"));
                    }
                },
            );
        }

        /// What the form lacks before it can be saved: a name, a number, and one a phone could
        /// dial, 3 digits or more (P-25) and no more than a real number has (#31).
        fn missing(&self) -> Option<String> {
            if self.form.name.trim().is_empty() {
                Some(t!("contacts:errors.nameRequired"))
            } else if self.form.phone.trim().is_empty() {
                Some(t!("contacts:errors.phoneRequired"))
            } else if !nijii_core::phone::is_usable_phone(&self.form.phone) {
                Some(t!("contacts:errors.phoneInvalid"))
            } else {
                None
            }
        }

        fn toggle_notify(&mut self) {
            self.form.notify = !self.form.notify;
        }
    }

    // Add Contact (filled) and Import (outlined in the primary ink), one height, side by side.
    component AddButtons(add_tag, import_tag) {
        Row(gap: sm, fill: true) {
            Row(gap: sm, justify: center, action: add, id: add_tag, radius: radius_lg, background: primary, padding: lg) {
                Icon("plus", size: 20, color: on_primary, decorative: true)
                Text(t("contacts:addContact"), style: body_bold, color: on_primary, lines: 1)
            }
            Row(gap: sm, justify: center, action: import, enabled: !importing, id: import_tag, radius: radius_lg,
                background: surface, border: primary_text, border_width: 1.5, padding: lg) {
                Icon("square.and.arrow.down", size: 18, color: primary_text, decorative: true)
                Text(import_words, style: body_bold, color: primary_text, lines: 1)
            }
        }
    }

    // Call (green, the action) and Edit (outlined, neutral): 48 circles, named for the contact.
    component CallButton(tap, tag, heading) {
        Row(gap: 0, justify: center, action: tap, id: tag, label: heading, frame: 48, radius: round, background: success,
            fill: false) {
            Icon("phone.fill", size: 18, color: on_status, decorative: true)
        }
    }
    component EditButton(tap, tag, heading) {
        Row(gap: 0, justify: center, action: tap, id: tag, label: heading, frame: 48, radius: round, border: input_border,
            fill: false) {
            Icon("pencil", size: 18, color: text, decorative: true)
        }
    }

    view(on_enter: appeared, on_back: back) {
        Column(background: background) {
            if show_form {
                SaveHeader(heading: heading, tag: "contacts-title", back_tag: "contacts-back", save_words: save_words,
                           save_tag: "contacts-save", save: save)
                // No heading in the form: the header already says "Add Contact" / "Edit Contact".
                Scroll(gap: 0, padding: lg, background: background, padding_bottom: 56) {
                    FormField(heading: format!("{} *", t!("contacts:form.nameLabel")), value: form.name,
                              hint: t("contacts:form.namePlaceholder"), tag: "contacts-form-name", capitalize: words)
                    FormField(heading: format!("{} *", t!("contacts:form.phoneLabel")), value: form.phone,
                              hint: t("contacts:form.phonePlaceholder"), tag: "contacts-form-phone", keyboard: phone,
                              on_change: format_phone)
                    FormField(heading: t("contacts:form.relationshipLabel"), value: form.relationship,
                              hint: t("contacts:form.relationshipPlaceholder"), tag: "contacts-form-relationship",
                              capitalize: sentences)
                    FormArea(heading: t("contacts:form.addressLabel"), value: form.address, hint: t("contacts:form.addressPlaceholder"),
                             tag: "contacts-form-address")
                    Column(gap: sm, padding_bottom: lg) {
                        Text(t("contacts:form.roleLabel"), style: body_bold, color: text, margin_bottom: xs)
                        // Two columns at equal width (ChipGrid).
                        Row(gap: sm, align: top) {
                            Chip(symbol: "star.fill", words: t("contacts:roles.primary_caregiver"),
                                 tag: "contacts-form-role-primary_caregiver", chosen: form.role == "primary_caregiver",
                                 tap: set(form.role, "primary_caregiver"), fill: true)
                            Chip(symbol: "heart.fill", words: t("contacts:roles.caregiver"), tag: "contacts-form-role-caregiver",
                                 chosen: form.role == "caregiver", tap: set(form.role, "caregiver"), fill: true)
                        }
                        Row(gap: sm, align: top) {
                            Chip(symbol: "person.2.fill", words: t("contacts:roles.family"), tag: "contacts-form-role-family",
                                 chosen: form.role == "family", tap: set(form.role, "family"), fill: true)
                            Chip(symbol: "house.fill", words: t("contacts:roles.neighbor"), tag: "contacts-form-role-neighbor",
                                 chosen: form.role == "neighbor", tap: set(form.role, "neighbor"), fill: true)
                        }
                        Row(gap: sm, align: top) {
                            Chip(symbol: "person.fill", words: t("contacts:roles.friend"), tag: "contacts-form-role-friend",
                                 chosen: form.role == "friend", tap: set(form.role, "friend"), fill: true)
                            Chip(symbol: "ellipsis", words: t("contacts:roles.other"), tag: "contacts-form-role-other",
                                 chosen: form.role == "other", tap: set(form.role, "other"), fill: true)
                        }
                    }
                    // The whole row is the switch: screen readers read its words and whether it's on.
                    Row(gap: md, action: toggle_notify, id: "contacts-form-notify", checked: form.notify,
                        radius: radius_lg, background: input_background, border: input_border, padding: md,
                        margin_bottom: lg) {
                        Column(gap: xxs, fill: true) {
                            Text(t("contacts:notifyInEmergency"), style: body_large, weight: medium, color: text)
                            Text(t("contacts:notifyHint"), style: caption, color: text_secondary)
                        }
                        Switch(on: form.notify)
                    }
                    FormArea(heading: t("contacts:form.notesLabel"), value: form.notes, hint: t("contacts:form.notesPlaceholder"),
                             tag: "contacts-form-notes")
                    if editing.is_some() {
                        DeleteButton(words: t("contacts:deleteModal.title"), tag: "contacts-form-delete", tap: delete)
                    }
                }
            } else {
                ScreenHeader(heading: heading, tag: "contacts-title", back_tag: "contacts-back")
                Scroll(gap: 0, padding: lg, background: background, padding_bottom: 40) {
                    if contacts.is_empty() {
                        // 60 above and below, md between, sm more under the circle and above the
                        // buttons.
                        Column(gap: md, padding_x: xxl, padding_y: 60, align: center, fill: true) {
                            Icon("person.2.fill", size: 40, color: primary_text, decorative: true, frame: 88, radius: round,
                                 background: primary_light, margin_bottom: sm)
                            Text(t("contacts:noContacts.title"), style: title, color: text, align: center)
                            Text(t("contacts:noContacts.body"), color: text_secondary, align: center)
                            AddButtons(add_tag: "contacts-empty-add", import_tag: "contacts-empty-import", margin_top: sm)
                        }
                    } else {
                        Text(t("common:nContacts", count: contacts.len()), color: text_secondary)
                        Text(t("contacts:reorderHint"), style: caption, color: text_secondary, margin_top: xxs,
                             margin_bottom: md)
                        for contact, index in contacts, reorder: move_contact {
                            Column(look: card, gap: 0, padding: lg, margin_bottom: md) {
                                Row(gap: 0, padding_bottom: if contact.alert { 0 } else { sm }) {
                                    // The handle: the cards drag into order (hold, then drag); screen
                                    // readers offer Move up and Move down, where there's room to move.
                                    if contact.first && contact.last {
                                        Row(gap: 0, justify: center, frame: 48, label: t("contacts:actions.reorderName", name: contact.name),
                                            fill: false) {
                                            Icon("line.3.horizontal", size: 24, color: text_secondary, decorative: true)
                                        }
                                    }
                                    if contact.first && !contact.last {
                                        Row(gap: 0, justify: center, frame: 48, label: t("contacts:actions.reorderName", name: contact.name),
                                            fill: false, actions: [(t("contacts:actions.moveDown"), move_down(index))]) {
                                            Icon("line.3.horizontal", size: 24, color: text_secondary, decorative: true)
                                        }
                                    }
                                    if contact.last && !contact.first {
                                        Row(gap: 0, justify: center, frame: 48, label: t("contacts:actions.reorderName", name: contact.name),
                                            fill: false, actions: [(t("contacts:actions.moveUp"), move_up(index))]) {
                                            Icon("line.3.horizontal", size: 24, color: text_secondary, decorative: true)
                                        }
                                    }
                                    if !contact.first && !contact.last {
                                        Row(gap: 0, justify: center, frame: 48, label: t("contacts:actions.reorderName", name: contact.name),
                                            fill: false, actions: [(t("contacts:actions.moveUp"), move_up(index)),
                                                                   (t("contacts:actions.moveDown"), move_down(index))]) {
                                            Icon("line.3.horizontal", size: 24, color: text_secondary, decorative: true)
                                        }
                                    }
                                    Column(fill: true, margin_end: md, gap: xs) {
                                        Text(contact.name, style: body_large, weight: semibold, color: text, lines: 1,
                                             id: format!("contacts-item-{index}-name"), fill: true)
                                        Text(contact.detail, style: caption, color: text_secondary, lines: 1)
                                    }
                                    CallButton(tap: call(index), tag: format!("contacts-item-{index}-call"),
                                               heading: t("contacts:actions.callName", name: contact.name), margin_end: sm)
                                    EditButton(tap: edit(index), tag: format!("contacts-item-{index}-edit"),
                                               heading: t("contacts:actions.editName", name: contact.name))
                                }
                                if contact.alert {
                                    // Its own row under the role, lined up with the name.
                                    Row(gap: 0, margin_start: 48, margin_top: xs, margin_bottom: sm) {
                                        Row(gap: xs, radius: radius_md, background: primary_light, padding_x: sm,
                                            padding_y: 3, fill: false) {
                                            Icon("checkmark.circle.fill", size: 16, color: primary_text, decorative: true)
                                            Text(t("contacts:alertCircleBadge"), style: caption, weight: semibold,
                                                 color: primary_text)
                                        }
                                    }
                                }
                                if !contact.address.is_empty() {
                                    Row(gap: sm) {
                                        Icon("location", size: 14, color: icon, decorative: true)
                                        Text(contact.address, color: text, lines: 2, fill: true)
                                    }
                                }
                            }
                        }
                        // With one contact, nobody else is called if they don't answer: said right
                        // above Add, quietly (no action of its own), read as one.
                        if contacts.len() == 1 {
                            Row(gap: md, radius: radius_lg, background: surface_variant, border: border, padding: lg,
                                margin_bottom: sm, label: format!("{} {}", t!("contacts:secondContact.title"),
                                t!("contacts:secondContact.body", name = self.only_name()))) {
                                Icon("person.fill", size: 20, color: primary_text, decorative: true, frame: 40,
                                     radius: round, background: icon_container)
                                Column(gap: xxs, fill: true) {
                                    Text(t("contacts:secondContact.title"), style: body_bold, color: text)
                                    Text(t("contacts:secondContact.body", name: self.only_name()), style: caption, color: text_secondary)
                                }
                            }
                        }
                        AddButtons(add_tag: "contacts-add", import_tag: "contacts-import", margin_top: sm)
                    }
                }
            }
        }
    }
}

/// What an import does with the picker's answer: opens the form with the person (their number
/// as it's typed), or says why not; a cancel says nothing. A number already in the list is
/// refused (nijii's phoneKey).
#[derive(Debug, PartialEq)]
pub(crate) enum Imported {
    Open { name: String, phone: String },
    Refused { validation: bool, message: String },
    Nothing,
}

pub(crate) fn imported(pick: ferrotwin_contacts::Pick, rows: &[ContactEntity]) -> Imported {
    let refuse = |validation: bool, message: String| Imported::Refused { validation, message };
    match pick {
        ferrotwin_contacts::Pick::Picked { name, phone } => {
            let (name, phone) = (name.trim().to_owned(), phone.trim().to_owned());
            let key = phone_key(&phone);
            if phone.is_empty() {
                refuse(true, t!("contacts:errors.noPhoneToImport"))
            } else if name.is_empty() {
                refuse(true, t!("contacts:errors.noNameToImport"))
            } else if !key.is_empty() && rows.iter().any(|c| phone_key(&c.phone) == key) {
                refuse(true, t!("contacts:errors.duplicatePhone"))
            } else {
                Imported::Open { name, phone: nijii_core::phone::format_phone_input(&phone) }
            }
        }
        // The phone picker asks for no permission, so it's never denied; read as a failure if
        // it ever is.
        ferrotwin_contacts::Pick::Failed | ferrotwin_contacts::Pick::Denied => refuse(false, t!("contacts:errors.importFailed")),
        ferrotwin_contacts::Pick::Cancelled => Imported::Nothing,
    }
}

/// The key two numbers share when they're the same person (nijii's phoneKey).
fn phone_key(phone: &str) -> String {
    nijii_core::phone::normalize_sms_recipient(phone).trim_start_matches('+').to_owned()
}

fn item(c: &ContactEntity) -> ContactItem {
    let role = ROLES.iter().find(|r| c.role.as_deref() == Some(**r)).copied().unwrap_or("other");
    let role = ferrotwin::i18n::format(&format!("contacts:roles.{role}"), &[]);
    let detail = match c.relationship.as_deref().filter(|r| !r.is_empty()) {
        Some(relationship) => format!("{role} • {relationship}"),
        None => role,
    };
    ContactItem {
        name: c.name.clone(),
        detail,
        alert: c.notify_on_emergency,
        address: c.address.clone().unwrap_or_default(),
        first: false,
        last: false,
    }
}

#[cfg(test)]
mod tests {
    use nijii_core::store::ContactEntity;
    use ferrotwin_contacts::Pick;

    use super::{imported, Contacts, Imported};
    use crate::components::says;

    fn catalog() {
        ferrotwin::i18n::install(crate::CATALOG);
    }

    /// Fewer than three digits is no number to call or text: Save says so (P-25, b357f4b).
    #[test]
    fn a_contact_needs_a_usable_number() {
        catalog();
        let mut contacts = Contacts::default();
        contacts.open(None);
        assert!(says(&contacts.missing().unwrap(), "contacts:errors.nameRequired"));
        contacts.form.name = "Ana".into();
        assert!(says(&contacts.missing().unwrap(), "contacts:errors.phoneRequired"));
        contacts.form.phone = "55".into();
        assert!(says(&contacts.missing().unwrap(), "contacts:errors.phoneInvalid"));
        contacts.form.phone = "911".into();
        assert_eq!(contacts.missing(), None);
    }

    /// No phone number has more than 15 digits (E.164): a longer one, typed or imported, keeps
    /// every digit, so nothing is saved that the user didn't enter, and Save says so (#31).
    #[test]
    fn a_number_too_long_to_be_real_is_refused() {
        catalog();
        let mut contacts = Contacts::default();
        contacts.open(None);
        contacts.form.name = "Ana".into();
        contacts.form.phone = "5".repeat(24);
        contacts.format_phone();
        assert_eq!(contacts.form.phone, "5".repeat(24), "no digit dropped");
        assert!(says(&contacts.missing().unwrap(), "contacts:errors.phoneInvalid"));

        let Imported::Open { phone, .. } = imported(Pick::Picked { name: "Ana".into(), phone: "+44 1234 5678 901234".into() }, &[]) else {
            panic!("the import opens the form");
        };
        contacts.form.phone = phone;
        assert!(says(&contacts.missing().unwrap(), "contacts:errors.phoneInvalid"));

        contacts.form.phone = "+44 1234 5678 90123".into();
        assert_eq!(contacts.missing(), None, "15 digits");
        contacts.form.phone = "555-123-4567 x12".into();
        contacts.format_phone();
        assert_eq!(contacts.form.phone, "(555) 123-4567 ext. 12", "an extension kept apart");
        assert_eq!(contacts.missing(), None);
    }

    /// An extension typed on the phone pad, "#" then its digits, stays an extension: the "#" is
    /// kept until a digit follows it, so the digits never join the number (#31).
    #[test]
    fn an_extension_can_be_typed() {
        catalog();
        let mut contacts = Contacts::default();
        contacts.open(None);
        contacts.form.name = "Ana".into();
        for key in "5551234567#123456".chars() {
            contacts.form.phone.push(key);
            contacts.format_phone();
        }
        assert_eq!(contacts.form.phone, "(555) 123-4567 ext. 123456");
        assert_eq!(contacts.missing(), None);

        // Backspace past the extension's digits and its "ext." leaves the number.
        for _ in 0..7 {
            contacts.form.phone.pop();
            contacts.format_phone();
        }
        assert_eq!(contacts.form.phone, "(555) 123-4567");
    }

    /// The picked number opens the form; one without a number or name, or one already saved, is
    /// refused with the reason; a failure says so; a cancel says nothing.
    #[test]
    fn an_import_opens_the_form_or_says_why_not() {
        catalog();
        let picked = |name: &str, phone: &str| Pick::Picked { name: name.into(), phone: phone.into() };
        let saved = [ContactEntity { name: "John".into(), phone: "(555) 123-4567".into(), ..Default::default() }];
        assert_eq!(imported(picked(" Ana ", "5559876543"), &saved), Imported::Open { name: "Ana".into(), phone: "(555) 987-6543".into() });
        let refused = |pick| match imported(pick, &saved) {
            Imported::Refused { validation, message } => (validation, message),
            other => panic!("{other:?}"),
        };
        assert!(refused(picked("Ana", "")).0 && says(&refused(picked("Ana", "")).1, "contacts:errors.noPhoneToImport"));
        assert!(says(&refused(picked("", "5559876543")).1, "contacts:errors.noNameToImport"));
        let (validation, message) = refused(picked("John again", "555.123.4567"));
        assert!(validation && says(&message, "contacts:errors.duplicatePhone"), "{message}");
        let (validation, message) = refused(Pick::Failed);
        assert!(!validation && says(&message, "contacts:errors.importFailed"), "{message}");
        assert_eq!(imported(Pick::Cancelled, &saved), Imported::Nothing);
    }
}
