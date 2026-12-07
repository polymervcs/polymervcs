//! Checks that integration tests can reach `common::testing`.

use common::testing;

#[test]
fn integration_tests_can_use_the_testing_module() {
    assert_eq!(testing::sorted(["b", "a"]), vec!["a", "b"]);
}
