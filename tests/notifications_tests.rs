use focusdot::notifications::{
    break_complete_message, focus_complete_message, overtime_started_message, NotificationCopy,
};

fn has_digit(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
}

#[test]
fn focus_message_names_the_break_only() {
    let msg: NotificationCopy = focus_complete_message(5);
    assert_eq!(msg.title, "Focus done");
    assert_eq!(msg.body, "5 min break.");
    assert_eq!(focus_complete_message(1).body, "1 min break.");
}

#[test]
fn focus_message_leaves_daily_statistics_out() {
    let msg = focus_complete_message(25);
    assert!(!msg.body.contains("today"));
    assert!(!msg.body.contains("session"));
}

#[test]
fn break_message_points_at_the_next_focus_without_numbers() {
    let msg: NotificationCopy = break_complete_message();
    assert_eq!(msg.title, "Break over");
    assert_eq!(msg.body, "Start the next focus when you are ready.");
    assert!(!has_digit(&msg.body));
}

#[test]
fn overtime_message_uses_the_button_name() {
    let copy = overtime_started_message();
    assert_eq!(copy.title, "Overtime");
    assert!(copy.body.contains("Finish focus"));
    assert!(!copy.body.contains("Stop"));
}

#[test]
fn no_message_uses_a_bare_counted_noun() {
    let copies = [
        focus_complete_message(5),
        break_complete_message(),
        overtime_started_message(),
    ];
    for copy in copies {
        let text = format!("{} {}", copy.title, copy.body).to_lowercase();
        assert!(!text.contains("1 sessions"), "{text}");
        assert!(!text.contains("1 days"), "{text}");
    }
}
