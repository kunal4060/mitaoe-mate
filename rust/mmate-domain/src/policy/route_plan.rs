//! The route policy with no I/O and no clock, as page-proto's page machines are: [`RoutePlan`]
//! says which route is active and keeps the skips. The caller passes `now` (unix seconds).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum Route {
    #[default]
    Direct,
    Proxy,
}

impl Route {
    /// Student-facing route label: the one owner of `"Direct"` / `"Data saver"`.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Direct => "Direct",
            Self::Proxy => "Data saver",
        }
    }

    /// Parses a logged route token (`"Direct"`, `"Proxy"`, `"Data saver"`), ignoring case.
    pub fn parse_log(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("direct") {
            Some(Self::Direct)
        } else if trimmed.eq_ignore_ascii_case("proxy")
            || trimmed.eq_ignore_ascii_case("data saver")
        {
            Some(Self::Proxy)
        } else {
            None
        }
    }
}

/// A route skipped after it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct SkippedRoute {
    pub route: Route,
    /// Unix seconds.
    pub until: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct RouteStatus {
    pub chosen: Route,
    /// None before ERP answered by any route.
    pub last_use: Option<LastRouteUse>,
    pub skipped: Vec<SkippedRoute>,
    /// Seconds until the soonest skip ends (read the status again then); None without one.
    pub retry_in_secs: Option<i64>,
}

/// The route ERP's last answer came by, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct LastRouteUse {
    pub route: Route,
    /// Unix seconds.
    pub at: i64,
}

/// How long a failed route is skipped before it is tried again.
pub const SKIP_S: i64 = 5 * 60;

/// How a try over a route went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// ERP's answer came by it.
    Used,
    /// It failed, for this reason.
    Failed(String),
}

/// The chosen route and the ones skipped after they failed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoutePlan {
    chosen: Route,
    /// `(failed_at, reason)` in unix seconds.
    skipped: BTreeMap<Route, (i64, String)>,
    last: Option<(Route, i64)>,
}

fn skip_remaining_secs(failed_at: i64, now: i64) -> Option<i64> {
    if now < failed_at {
        return None;
    }
    let elapsed = i128::from(now) - i128::from(failed_at);
    if elapsed < i128::from(SKIP_S) {
        i64::try_from(i128::from(SKIP_S) - elapsed).ok()
    } else {
        None
    }
}

fn skip_active(failed_at: i64, now: i64) -> bool {
    skip_remaining_secs(failed_at, now).is_some()
}

impl RoutePlan {
    pub const fn new() -> Self {
        Self {
            chosen: Route::Direct,
            skipped: BTreeMap::new(),
            last: None,
        }
    }

    /// The student's chosen route.
    pub const fn chosen(&self) -> Route {
        self.chosen
    }

    /// Drops skips that are no longer live at `now` (expired, or the wall
    /// clock jumped back before the failure). Observed dead is dead: left
    /// in place, the entry's future `failed_at` would also refuse the
    /// next genuine failure as "stale" in [`Self::on_result`], so the
    /// route could fail forever without ever being skipped again.
    fn prune(&mut self, now: i64) {
        self.skipped
            .retain(|_, (failed_at, _)| skip_active(*failed_at, now));
    }

    /// Whether `route` should be tried now: it is the chosen route and isn't skipped.
    pub fn active(&mut self, route: Route, now: i64) -> bool {
        self.prune(now);
        self.chosen == route && !self.skipped.contains_key(&route)
    }

    pub fn on_result(&mut self, route: Route, outcome: Outcome, now: i64) {
        // Concurrent tries can report out of order: a stale result must not
        // clear a newer skip, replace a newer failure, or move `last`
        // backwards.
        match outcome {
            Outcome::Used => {
                if self
                    .skipped
                    .get(&route)
                    .is_none_or(|(failed_at, _)| *failed_at <= now)
                {
                    self.skipped.remove(&route);
                }
                if self.last.is_none_or(|(_, at)| at <= now) {
                    self.last = Some((route, now));
                }
            }
            Outcome::Failed(reason) => {
                // No "superseded by a newer success" guard here: the
                // caller stamps `now` when the result is reported, so a
                // failure older than `last` cannot be a stale report
                // overtaken by a success — it is the newest report, made
                // after the wall clock jumped backwards. Refusing it
                // would leave the route unskipped (and re-tried without
                // backoff) for as long as the clock stays behind the
                // last success. A newer skip still wins, so an older
                // failure cannot shorten an existing skip.
                if self
                    .skipped
                    .get(&route)
                    .is_none_or(|(failed_at, _)| *failed_at <= now)
                {
                    self.skipped.insert(route, (now, reason));
                }
            }
        }
    }

    /// `route` chosen, with earlier failures forgotten so it is tried straight away.
    pub fn choose(&mut self, route: Route) {
        self.chosen = route;
        self.skipped.clear();
    }

    /// Back to Direct with nothing skipped or used.
    pub fn forget(&mut self) {
        self.choose(Route::Direct);
        self.last = None;
    }

    pub fn status(&mut self, now: i64) -> RouteStatus {
        self.prune(now);
        let mut active_skips: Vec<(i64, SkippedRoute)> = self
            .skipped
            .iter()
            .filter_map(|(route, (failed_at, reason))| {
                let remaining = skip_remaining_secs(*failed_at, now)?;
                Some((
                    remaining,
                    SkippedRoute {
                        route: *route,
                        until: failed_at.saturating_add(SKIP_S),
                        reason: reason.clone(),
                    },
                ))
            })
            .collect();
        active_skips.sort_by_key(|(remaining, _)| *remaining);
        let retry_in_secs = active_skips.first().map(|(remaining, _)| *remaining);
        let skipped = active_skips.into_iter().map(|(_, skip)| skip).collect();
        RouteStatus {
            chosen: self.chosen,
            last_use: self.last.map(|(route, at)| LastRouteUse { route, at }),
            retry_in_secs,
            skipped,
        }
    }
}

#[cfg(test)]
mod tests;
