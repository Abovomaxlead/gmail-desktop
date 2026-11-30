//! Pure pre-flight validation for the vacation (auto-reply) responder, run
//! before the server-first update. Returns a human-readable error when the
//! payload is not savable: a disabled responder is always savable, an enabled
//! one needs a non-blank body, and an end date (if set) must not precede the
//! start date.

use crate::types::VacationSettings;

pub fn vacation_validate(v: &VacationSettings) -> Option<&'static str> {
    if !v.enabled {
        return None;
    }
    if v.body_plain_text.trim().is_empty() {
        return Some("Add a message before turning the responder on.");
    }
    if let (Some(start), Some(end)) = (v.start_time, v.end_time)
        && end < start
    {
        return Some("The last day cannot be before the first day.");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> VacationSettings {
        VacationSettings {
            enabled: true,
            subject: "Out of office".into(),
            body_plain_text: "Back Monday.".into(),
            restrict_to_contacts: false,
            start_time: None,
            end_time: None,
        }
    }

    #[test]
    fn cases() {
        let cases: Vec<(&str, VacationSettings, bool)> = vec![
            ("enabled + subject + body + no bounds", base(), false),
            ("subject-less allowed", VacationSettings { subject: String::new(), ..base() }, false),
            ("empty body", VacationSettings { body_plain_text: String::new(), ..base() }, true),
            ("whitespace-only body", VacationSettings { body_plain_text: "   \n\t ".into(), ..base() }, true),
            ("end before start", VacationSettings { start_time: Some(2000), end_time: Some(1000), ..base() }, true),
            ("end equal to start", VacationSettings { start_time: Some(1000), end_time: Some(1000), ..base() }, false),
            ("end after start", VacationSettings { start_time: Some(1000), end_time: Some(2000), ..base() }, false),
            ("only start", VacationSettings { start_time: Some(1000), ..base() }, false),
            (
                "disabled ignores everything",
                VacationSettings {
                    enabled: false,
                    body_plain_text: String::new(),
                    start_time: Some(2000),
                    end_time: Some(1000),
                    ..base()
                },
                false,
            ),
        ];
        for (name, v, expect_error) in cases {
            assert_eq!(vacation_validate(&v).is_some(), expect_error, "{name}");
        }
    }
}
