use super::tabs::next_active_after_close;

#[test]
fn closing_last_tab_leaves_no_active_tab() {
    assert_eq!(next_active_after_close(Some(0), 0, 1), None);
    assert_eq!(next_active_after_close(None, 0, 1), None);
}

#[test]
fn closing_before_active_shifts_active_left() {
    assert_eq!(next_active_after_close(Some(2), 0, 3), Some(1));
    assert_eq!(next_active_after_close(Some(1), 0, 2), Some(0));
    assert_eq!(next_active_after_close(Some(3), 1, 5), Some(2));
}

#[test]
fn closing_after_active_keeps_active_index() {
    assert_eq!(next_active_after_close(Some(0), 2, 3), Some(0));
    assert_eq!(next_active_after_close(Some(1), 3, 5), Some(1));
}

#[test]
fn closing_active_tab_prefers_same_slot_then_previous() {
    assert_eq!(next_active_after_close(Some(1), 1, 3), Some(1));
    assert_eq!(next_active_after_close(Some(2), 2, 3), Some(1));
    assert_eq!(next_active_after_close(Some(0), 0, 2), Some(0));
    assert_eq!(next_active_after_close(Some(1), 1, 2), Some(0));
}

#[test]
fn closing_background_tab_without_active_keeps_none() {
    assert_eq!(next_active_after_close(None, 1, 4), None);
}
