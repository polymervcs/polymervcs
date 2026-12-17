#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::print_stdout,
    reason = "test code, where a panic is a failed test"
)]

use tracing_subscriber::layer::SubscriberExt;

use super::*;

// One test, since the buffer is shared by the whole process
#[test]
fn keeps_the_last_lines_with_their_fields() {
    let subscriber = Registry::default().with(BufferLayer);
    tracing::subscriber::with_default(subscriber, || {
        tracing::warn!(path = "a/b", count = 3, "first {}", 1);
        let kept = lines();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].level, Level::WARN);
        assert_eq!(kept[0].target, module_path!());
        assert_eq!(kept[0].message, r#"first 1 path="a/b" count=3"#);

        let changed = subscribe();
        for n in 0..CAPACITY + 10 {
            tracing::trace!("{n}");
        }
        assert!(changed.has_changed().unwrap());
        let kept = lines();
        assert_eq!(kept.len(), CAPACITY);
        assert_eq!(kept.first().unwrap().message, "10");
        assert_eq!(kept.last().unwrap().message, (CAPACITY + 9).to_string());
        assert_eq!(kept.last().unwrap().id, CAPACITY as u64 + 10);

        clear();
        assert!(lines().is_empty());
    });
}
