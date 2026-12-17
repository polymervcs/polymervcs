use std::{fmt::{Display, Formatter}};

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, PartialEq, ValueEnum, Serialize, Deserialize)]
pub(crate) enum LoginType {
    #[default]
    SelfManaged,
    //PolymerVCS,
}

impl Display for LoginType {
    #[expect(clippy::expect_used, reason = "no value is skipped, so each has a possible value")]
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.to_possible_value()
            .expect("no values are skipped")
            .get_name()
            .fmt(f)
    }
}