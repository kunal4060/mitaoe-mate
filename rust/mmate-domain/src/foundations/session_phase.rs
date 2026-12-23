//! Pure app session phase state machine: where the app is between launch and the shell,
//! moved only by [`next`].

/// What the student can do about an [`InviteStatus::Failed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum InviteFailureKind {
    /// No connection: checked again once it is back.
    Offline,
    /// Trying again may work.
    Retry,
    /// Only a new ERP sign-in helps: the saved one no longer works.
    SignInAgain,
}

/// Why the app is paused on the invite-only access gate before entering the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum InviteStatus {
    /// Checking the Convex feature flag / invite list.
    Checking,
    /// Invite-only is active and this student isn't on the list yet (watching Convex live).
    NotInvited {
        regno: String,
        message: Option<String>,
        discord_url: Option<String>,
    },
    /// Student is allowed; running Burn-After-Proving account verification with the server.
    Verifying { regno: String },
    /// Could not reach Convex or complete account verification.
    Failed {
        regno: Option<String>,
        message: String,
        kind: InviteFailureKind,
    },
}

/// Where the app is between start and the shell: one phase at a time, moved only by [`next`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum AppPhase {
    /// The core is starting.
    Booting,
    /// The core didn't start; `message` shows instead of the app.
    BootFailed {
        message: String,
    },
    SignedOut,
    /// Signed in: the saved semester pick is being read (after the last student's things went).
    LoadingAccount {
        user: String,
    },
    /// Signed in, paused on the invite-only check or Burn-After-Proving account verification.
    InviteGate {
        user: String,
        status: InviteStatus,
    },
    /// A real semester choice is waiting (demo/backup lists with more than one
    /// option and no pick); `first_time`: the setup page (`Onboarding`) follows
    /// the pick. A real MITAOE account never lands here: MasterSoft fixes the
    /// student's current term, so there is nothing to choose — entry is direct
    /// (`Onboarding`/`Ready`) and term discovery runs in the background.
    PickingSemester {
        user: String,
        first_time: bool,
    },
    Onboarding {
        user: String,
    },
    Ready {
        user: String,
    },
}

/// How far this install got with the setup page after first entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum Setup {
    /// First entry has not finished here yet: the setup page comes first.
    #[default]
    NotYet,
    /// Entered, and the setup page is not done (the app closed on it): it opens again.
    Pending,
    Done,
}

/// What moves [`AppPhase`] on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum SessionEvent {
    BootError {
        message: String,
    },
    /// Core reported who is signed in: `user`, or nobody (`None`).
    Account {
        user: Option<String>,
    },
    /// Invite-only gate update (including live revocation while using the app).
    AccessGate {
        status: InviteStatus,
    },
    /// The saved pick was read: `picked` a semester, and whether a real
    /// choice exists (`pickable`: more than one option, as in demo/backup
    /// lists). Not picked and not pickable is the real MITAOE account —
    /// current term fixed by ERP, discovery still to run — and enters
    /// directly instead of gating on a picker with nothing to pick.
    AccountRead {
        picked: bool,
        pickable: bool,
        setup: Setup,
    },
    /// The semester pick came or went (picked in the sheet, or forgotten);
    /// `pickable` as in [`SessionEvent::AccountRead`].
    PickChanged {
        picked: bool,
        pickable: bool,
        setup: Setup,
    },
    OnboardingDone,
}

impl AppPhase {
    /// The signed-in username, for the avatar; `None` when signed out or booting.
    pub fn user(&self) -> Option<&str> {
        match self {
            Self::Booting | Self::BootFailed { .. } | Self::SignedOut => None,
            Self::LoadingAccount { user }
            | Self::InviteGate { user, .. }
            | Self::PickingSemester { user, .. }
            | Self::Onboarding { user }
            | Self::Ready { user } => Some(user.as_str()),
        }
    }

    /// Whether a student is signed in (the account may still be loading).
    pub fn signed_in(&self) -> bool {
        self.user().is_some()
    }
}

/// `phase` after `event`; an event that doesn't apply leaves `phase` unchanged.
pub fn next(phase: AppPhase, event: SessionEvent) -> AppPhase {
    match event {
        SessionEvent::BootError { message } => match phase {
            AppPhase::Booting => AppPhase::BootFailed { message },
            other => other,
        },
        SessionEvent::Account { user } => match phase {
            AppPhase::BootFailed { .. } => phase,
            // A blank username is nobody signed in, never a signed-in
            // phase with an empty identity.
            _ => match user
                .map(|user| user.trim().to_owned())
                .filter(|user| !user.is_empty())
            {
                None => AppPhase::SignedOut,
                Some(incoming) => {
                    // The same student (their status changed): where they are stays.
                    if phase
                        .user()
                        .is_some_and(|current| current.eq_ignore_ascii_case(&incoming))
                    {
                        phase
                    } else {
                        // Signed in, or another student over the last one: their pick is read again.
                        AppPhase::LoadingAccount { user: incoming }
                    }
                }
            },
        },
        SessionEvent::AccessGate { status } => match phase {
            AppPhase::LoadingAccount { user }
            | AppPhase::InviteGate { user, .. }
            | AppPhase::PickingSemester { user, .. }
            | AppPhase::Onboarding { user }
            | AppPhase::Ready { user } => AppPhase::InviteGate { user, status },
            other => other,
        },
        SessionEvent::AccountRead {
            picked,
            pickable,
            setup,
        } => match phase {
            AppPhase::LoadingAccount { user } | AppPhase::InviteGate { user, .. } => {
                if !picked && pickable {
                    // Demo/backup list with an actual choice: ask.
                    AppPhase::PickingSemester {
                        user,
                        first_time: setup != Setup::Done,
                    }
                } else if setup == Setup::Pending || (!picked && setup == Setup::NotYet) {
                    // Direct entry, first time (or setup left open): the
                    // setup page, with term discovery behind it. A saved
                    // pick with `NotYet` is a returning install from before
                    // setup was tracked — straight to the shell, as before.
                    AppPhase::Onboarding { user }
                } else {
                    AppPhase::Ready { user }
                }
            }
            other => other,
        },
        SessionEvent::PickChanged {
            picked,
            pickable,
            setup,
        } => match phase {
            // Picked, or the choice went away under the gate (the list
            // shrank to the one fixed term / discovery failed): leave the
            // picker either way — it must never trap.
            AppPhase::PickingSemester { user, first_time } if picked || !pickable => {
                if first_time {
                    AppPhase::Onboarding { user }
                } else {
                    AppPhase::Ready { user }
                }
            }
            // Forgotten pick with a real choice left: ask again. With no
            // choice (sole fixed term forgotten, discovery failed) the
            // shell stays up degraded until background discovery re-picks.
            AppPhase::Ready { user } if !picked && pickable => AppPhase::PickingSemester {
                user,
                first_time: setup != Setup::Done,
            },
            other => other,
        },
        SessionEvent::OnboardingDone => match phase {
            AppPhase::Onboarding { user } => AppPhase::Ready { user },
            other => other,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(events: impl IntoIterator<Item = SessionEvent>) -> AppPhase {
        events.into_iter().fold(AppPhase::Booting, next)
    }

    fn out() -> SessionEvent {
        SessionEvent::Account { user: None }
    }

    fn account(user: &str) -> SessionEvent {
        SessionEvent::Account {
            user: Some(user.to_owned()),
        }
    }

    #[test]
    fn start_signed_out_then_sign_in_with_a_choice_picks_and_onboards() {
        assert_eq!(AppPhase::SignedOut, run([out()]));
        assert_eq!(
            AppPhase::LoadingAccount {
                user: "22BCE1".into()
            },
            run([out(), account("22BCE1")])
        );
        let picking = run([
            out(),
            account("22BCE1"),
            SessionEvent::AccountRead {
                picked: false,
                pickable: true,
                setup: Setup::NotYet,
            },
        ]);
        assert_eq!(
            AppPhase::PickingSemester {
                user: "22BCE1".into(),
                first_time: true,
            },
            picking
        );
        let onboarding = next(
            picking,
            SessionEvent::PickChanged {
                picked: true,
                pickable: false,
                setup: Setup::NotYet,
            },
        );
        assert_eq!(
            AppPhase::Onboarding {
                user: "22BCE1".into()
            },
            onboarding
        );
        assert_eq!(
            AppPhase::Ready {
                user: "22BCE1".into()
            },
            next(onboarding, SessionEvent::OnboardingDone)
        );
    }

    #[test]
    fn a_real_account_with_no_choice_enters_directly_never_the_picker() {
        // MITAOE fixes the current term: no pick and nothing pickable is a
        // first real sign-in (discovery runs behind entry), not a gate.
        let read = |setup| SessionEvent::AccountRead {
            picked: false,
            pickable: false,
            setup,
        };
        assert_eq!(
            AppPhase::Onboarding {
                user: "22BCE1".into()
            },
            run([out(), account("22BCE1"), read(Setup::NotYet)])
        );
        assert_eq!(
            AppPhase::Onboarding {
                user: "22BCE1".into()
            },
            run([account("22BCE1"), read(Setup::Pending)])
        );
        // Returning real account, discovery not landed yet: degraded shell.
        let ready = run([account("22BCE1"), read(Setup::Done)]);
        assert_eq!(
            AppPhase::Ready {
                user: "22BCE1".into()
            },
            ready
        );
        // Discovery failing / the sole term's pick forgotten does not trap
        // the shell back on a picker with nothing to pick...
        assert_eq!(
            AppPhase::Ready {
                user: "22BCE1".into()
            },
            next(
                ready,
                SessionEvent::PickChanged {
                    picked: false,
                    pickable: false,
                    setup: Setup::Done,
                },
            )
        );
        // ...and a picker whose choice shrank away exits instead of trapping.
        let picking = run([
            account("22BCE1"),
            SessionEvent::AccountRead {
                picked: false,
                pickable: true,
                setup: Setup::Done,
            },
        ]);
        assert_eq!(
            AppPhase::Ready {
                user: "22BCE1".into()
            },
            next(
                picking,
                SessionEvent::PickChanged {
                    picked: false,
                    pickable: false,
                    setup: Setup::Done,
                },
            )
        );
    }

    #[test]
    fn start_signed_in_with_a_pick_goes_straight_to_the_shell() {
        assert_eq!(
            AppPhase::Ready { user: "u".into() },
            run([
                account("u"),
                SessionEvent::AccountRead {
                    picked: true,
                    pickable: false,
                    setup: Setup::NotYet,
                },
            ])
        );
        // Onboarded before: the picker leads to the shell, not the setup page.
        let picking = run([
            account("u"),
            SessionEvent::AccountRead {
                picked: false,
                pickable: true,
                setup: Setup::Done,
            },
        ]);
        assert_eq!(
            AppPhase::Ready { user: "u".into() },
            next(
                picking,
                SessionEvent::PickChanged {
                    picked: true,
                    pickable: false,
                    setup: Setup::Done,
                },
            )
        );
    }

    #[test]
    fn a_setup_page_left_open_opens_again_after_a_restart() {
        assert_eq!(
            AppPhase::Onboarding { user: "u".into() },
            run([
                account("u"),
                SessionEvent::AccountRead {
                    picked: true,
                    pickable: false,
                    setup: Setup::Pending,
                },
            ])
        );
        assert_eq!(
            AppPhase::PickingSemester {
                user: "u".into(),
                first_time: true,
            },
            run([
                account("u"),
                SessionEvent::AccountRead {
                    picked: false,
                    pickable: true,
                    setup: Setup::Pending,
                },
            ])
        );
    }

    #[test]
    fn a_forgotten_pick_with_a_choice_opens_the_picker_again_and_sign_out_ends_any_phase() {
        let ready = run([
            account("u"),
            SessionEvent::AccountRead {
                picked: true,
                pickable: false,
                setup: Setup::Done,
            },
        ]);
        assert_eq!(
            AppPhase::PickingSemester {
                user: "u".into(),
                first_time: false,
            },
            next(
                ready.clone(),
                SessionEvent::PickChanged {
                    picked: false,
                    pickable: true,
                    setup: Setup::Done,
                },
            )
        );
        for phase in [
            AppPhase::LoadingAccount { user: "u".into() },
            AppPhase::PickingSemester {
                user: "u".into(),
                first_time: true,
            },
            AppPhase::Onboarding { user: "u".into() },
            ready,
        ] {
            assert_eq!(AppPhase::SignedOut, next(phase, out()));
        }
    }

    #[test]
    fn another_student_reads_their_pick_again_and_the_same_one_stays() {
        let ready = run([
            account("u"),
            SessionEvent::AccountRead {
                picked: true,
                pickable: false,
                setup: Setup::Done,
            },
        ]);
        assert_eq!(ready, next(ready.clone(), account("U")));
        assert_eq!(
            AppPhase::LoadingAccount { user: "v".into() },
            next(ready, account("v"))
        );
        let onboarding = AppPhase::Onboarding { user: "u".into() };
        assert_eq!(onboarding, next(onboarding.clone(), account("u")));
    }

    #[test]
    fn events_that_dont_apply_change_nothing() {
        let failed = run([SessionEvent::BootError {
            message: "no core".into(),
        }]);
        assert_eq!(
            AppPhase::BootFailed {
                message: "no core".into()
            },
            failed
        );
        assert_eq!(failed, next(failed.clone(), account("u")));
        assert_eq!(failed, next(failed.clone(), out()));
        assert_eq!(
            AppPhase::SignedOut,
            run([
                out(),
                SessionEvent::AccountRead {
                    picked: true,
                    pickable: false,
                    setup: Setup::Done,
                },
            ])
        );
        // The pick watch's first value, while the account is still read, waits for AccountRead.
        assert_eq!(
            AppPhase::LoadingAccount { user: "u".into() },
            run([
                account("u"),
                SessionEvent::PickChanged {
                    picked: true,
                    pickable: false,
                    setup: Setup::Done,
                },
            ])
        );
        assert_eq!(
            AppPhase::Ready { user: "u".into() },
            run([
                account("u"),
                SessionEvent::AccountRead {
                    picked: true,
                    pickable: false,
                    setup: Setup::Done,
                },
                SessionEvent::BootError {
                    message: "late error".into(),
                },
            ])
        );
        assert_eq!(
            AppPhase::Ready { user: "u".into() },
            next(
                AppPhase::Ready { user: "u".into() },
                SessionEvent::OnboardingDone
            )
        );
    }

    #[test]
    fn user_and_signed_in_helpers_cover_every_phase() {
        let unsigned = [
            AppPhase::Booting,
            AppPhase::BootFailed {
                message: "boom".into(),
            },
            AppPhase::SignedOut,
        ];
        for phase in unsigned {
            assert_eq!(phase.user(), None);
            assert!(!phase.signed_in());
        }

        let signed = [
            AppPhase::LoadingAccount {
                user: "22BCE1".into(),
            },
            AppPhase::InviteGate {
                user: "22BCE1".into(),
                status: InviteStatus::Checking,
            },
            AppPhase::PickingSemester {
                user: "22BCE1".into(),
                first_time: false,
            },
            AppPhase::Onboarding {
                user: "22BCE1".into(),
            },
            AppPhase::Ready {
                user: "22BCE1".into(),
            },
        ];
        for phase in signed {
            assert_eq!(phase.user(), Some("22BCE1"));
            assert!(phase.signed_in());
        }
    }

    #[test]
    fn invite_gate_blocks_clears_revokes_and_signs_out() {
        let checking = run([
            out(),
            account("22BCE1"),
            SessionEvent::AccessGate {
                status: InviteStatus::Checking,
            },
        ]);
        assert_eq!(
            AppPhase::InviteGate {
                user: "22BCE1".into(),
                status: InviteStatus::Checking,
            },
            checking
        );
        // Same user status event does not clobber InviteGate.
        assert_eq!(checking, next(checking.clone(), account("22bce1")));

        let not_invited = next(
            checking,
            SessionEvent::AccessGate {
                status: InviteStatus::NotInvited {
                    regno: "22BCE1".into(),
                    message: Some("Closed beta".into()),
                    discord_url: Some("https://discord.gg/mitaoemate".into()),
                },
            },
        );
        let ready = next(
            not_invited.clone(),
            SessionEvent::AccountRead {
                picked: true,
                pickable: false,
                setup: Setup::Done,
            },
        );
        assert_eq!(
            AppPhase::Ready {
                user: "22BCE1".into()
            },
            ready
        );

        // Live revocation while Ready moves straight back to InviteGate.
        let revoked = next(
            ready,
            SessionEvent::AccessGate {
                status: InviteStatus::NotInvited {
                    regno: "22BCE1".into(),
                    message: None,
                    discord_url: None,
                },
            },
        );
        assert!(matches!(
            revoked,
            AppPhase::InviteGate {
                status: InviteStatus::NotInvited { .. },
                ..
            }
        ));
        assert_eq!(AppPhase::SignedOut, next(revoked, out()));
        // A blank account is signed out; a padded spelling of the same
        // student does not restart their phase.
        assert_eq!(
            AppPhase::SignedOut,
            next(
                AppPhase::Ready { user: "u".into() },
                SessionEvent::Account {
                    user: Some("   ".into())
                }
            )
        );
        assert_eq!(
            AppPhase::Ready { user: "u".into() },
            next(AppPhase::Ready { user: "u".into() }, account("  U  "))
        );
        // SignedOut ignores AccessGate.
        assert_eq!(
            AppPhase::SignedOut,
            next(
                AppPhase::SignedOut,
                SessionEvent::AccessGate {
                    status: InviteStatus::Checking,
                }
            )
        );
    }
}
