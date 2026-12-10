#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationCopy {
    pub title: String,
    pub body: String,
}

/// Title says what ended, body says the next step: no daily statistics.
pub fn focus_complete_message(break_minutes: u32) -> NotificationCopy {
    NotificationCopy {
        title: "Focus done".to_string(),
        body: format!("{} min break.", break_minutes),
    }
}

pub fn break_complete_message() -> NotificationCopy {
    NotificationCopy {
        title: "Break over".to_string(),
        body: "Start the next focus when you are ready.".to_string(),
    }
}

pub fn overtime_started_message() -> NotificationCopy {
    NotificationCopy {
        title: "Overtime".to_string(),
        body: "Press Finish focus when you are done.".to_string(),
    }
}

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// Toast XML identical to what tauri-plugin-notification (tauri-winrt-notification 0.7)
/// produced: ToastGeneric, short, an empty subtitle line, and no sound.
pub fn toast_xml(copy: &NotificationCopy) -> String {
    format!(
        r#"<toast duration="short"><visual><binding template="ToastGeneric"><text id="1">{}</text><text id="2"></text><text id="3">{}</text></binding></visual><audio silent="true" /></toast>"#,
        escape_xml(&copy.title),
        escape_xml(&copy.body)
    )
}
