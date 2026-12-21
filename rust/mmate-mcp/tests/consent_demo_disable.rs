//! `disable_demo_allow_all` was the one consent-gate transition with no
//! caller and no test: revoking ends demo mode as a side effect, but
//! nothing pinned the explicit switch. If it ever stopped clearing the
//! flag, a mock core switched to a real one would keep granting read to
//! every client id.

use mmate_mcp::{ConsentGate, Scope};

#[test]
fn disabling_demo_allow_all_ends_it_but_keeps_real_grants() {
    let mut gate = ConsentGate::demo_allow_all();
    gate.grant("granted-client", Scope::Read);
    assert!(gate.check("anyone", Scope::Read).is_ok());

    gate.disable_demo_allow_all();

    assert!(
        gate.check("anyone", Scope::Read).is_err(),
        "allow-all must end for ungranted clients"
    );
    assert!(
        gate.check("granted-client", Scope::Read).is_ok(),
        "an explicit grant survives demo mode ending"
    );
    assert!(
        gate.check("", Scope::Read).is_err(),
        "an empty id matches nothing"
    );

    // Idempotent, and a deny-all gate stays deny-all.
    gate.disable_demo_allow_all();
    assert!(gate.check("anyone", Scope::Read).is_err());
    let mut deny = ConsentGate::deny_all();
    deny.disable_demo_allow_all();
    assert!(deny.check("anyone", Scope::Read).is_err());
}
