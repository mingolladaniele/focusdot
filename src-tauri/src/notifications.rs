use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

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

pub fn notify_focus_complete(app: &AppHandle, break_minutes: u32) -> Result<(), String> {
    let copy = focus_complete_message(break_minutes);
    app.notification()
        .builder()
        .title(&copy.title)
        .body(&copy.body)
        .show()
        .map_err(|e| e.to_string())
}

pub fn notify_overtime_started(app: &AppHandle) -> Result<(), String> {
    let copy = overtime_started_message();
    app.notification()
        .builder()
        .title(copy.title)
        .body(copy.body)
        .show()
        .map_err(|e| e.to_string())
}

pub fn notify_break_complete(app: &AppHandle) -> Result<(), String> {
    let copy = break_complete_message();
    app.notification()
        .builder()
        .title(&copy.title)
        .body(&copy.body)
        .show()
        .map_err(|e| e.to_string())
}
