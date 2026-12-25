//! Which services run on which dates.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::ids::ServiceId;

/// Every service with its exact dates. Weekly patterns and holiday exceptions
/// have already been worked out by the time this is built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Calendar {
    /// The first and last dates covered by MiWay's schedule, for all routes.
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    /// Route 90's services only.
    pub services: BTreeMap<ServiceId, BTreeSet<NaiveDate>>,
}

impl Calendar {
    /// Outside this range we know nothing, which differs from "no service".
    pub fn covers(&self, date: NaiveDate) -> bool {
        (self.valid_from..=self.valid_to).contains(&date)
    }

    pub fn runs_on(&self, service: &ServiceId, date: NaiveDate) -> bool {
        self.services
            .get(service)
            .is_some_and(|dates| dates.contains(&date))
    }

    /// The first date on or after `from` when any of these services runs.
    ///
    /// `impl Iterator` accepts any sequence, and `'a` says that the borrowed
    /// IDs only need to live as long as the caller's data.
    pub fn first_date<'a>(
        &self,
        services: impl Iterator<Item = &'a ServiceId>,
        from: NaiveDate,
    ) -> Option<NaiveDate> {
        services
            .filter_map(|service| self.services.get(service)?.range(from..).next().copied())
            .min()
    }
}
