//! Typed identifiers and the three resource classes.

use crate::error::OrbError;
use std::fmt;
use std::str::FromStr;

macro_rules! id {
    ($(#[$doc:meta])* $name:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u64);

        impl $name {
            pub const fn raw(self) -> u64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "-{:04}"), self.0)
            }
        }
    };
}

id!(
    /// A ledger account.
    AccountId,
    "acct"
);
id!(
    /// A unit of commissioned work held in escrow.
    JobId,
    "job"
);
id!(
    /// A provider's promise to deliver a quantity of a resource.
    CommitmentId,
    "cmt"
);
id!(
    /// A physical or virtual meter that reports a cumulative counter.
    MeterId,
    "mtr"
);
id!(
    /// A usage-based payment stream.
    StreamId,
    "str"
);

/// The three resources the basket is built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Resource {
    /// Electricity, counted in kilowatt-hours.
    Energy,
    /// Processing capacity, counted in GPU-hours.
    Compute,
    /// Accepted work, counted in reviewed task units.
    Work,
}

impl Resource {
    pub const ALL: [Resource; 3] = [Resource::Energy, Resource::Compute, Resource::Work];

    /// The counting unit used in reports.
    pub fn unit(self) -> &'static str {
        match self {
            Resource::Energy => "kWh",
            Resource::Compute => "GPU-h",
            Resource::Work => "task",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Resource::Energy => "energy",
            Resource::Compute => "compute",
            Resource::Work => "work",
        }
    }
}

impl fmt::Display for Resource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Resource {
    type Err = OrbError;

    fn from_str(s: &str) -> Result<Self, OrbError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "energy" => Ok(Resource::Energy),
            "compute" => Ok(Resource::Compute),
            "work" => Ok(Resource::Work),
            other => Err(OrbError::Parse(format!("resource {other:?}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_print_with_a_prefix() {
        assert_eq!(AccountId(7).to_string(), "acct-0007");
        assert_eq!(JobId(12).to_string(), "job-0012");
    }

    #[test]
    fn resources_round_trip() {
        for r in Resource::ALL {
            assert_eq!(r.name().parse::<Resource>().unwrap(), r);
        }
        assert!("steam".parse::<Resource>().is_err());
    }
}
