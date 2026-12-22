use std::sync::atomic::{AtomicUsize, Ordering};

use larp_native::hook::{HookError, OwnedTickHub};
use larp_native::profile;
use larp_native::tick::{
    GameContext, ScriptContextProof, TickRegistration, TickWatchdog, WatchdogConfig,
};

static CALLBACK_A_CALLS: AtomicUsize = AtomicUsize::new(0);
static CALLBACK_B_CALLS: AtomicUsize = AtomicUsize::new(0);
static CALLBACK_BAD_CALLS: AtomicUsize = AtomicUsize::new(0);

fn callback_a(ctx: GameContext) {
    assert!(ctx.script_thread_addr() != 0);
    CALLBACK_A_CALLS.fetch_add(1, Ordering::SeqCst);
}

fn callback_b(ctx: GameContext) {
    assert!(ctx.script_thread_addr() != 0);
    CALLBACK_B_CALLS.fetch_add(1, Ordering::SeqCst);
}

fn callback_bad(ctx: GameContext) {
    assert!(ctx.script_thread_addr() != 0);
    CALLBACK_BAD_CALLS.fetch_add(1, Ordering::SeqCst);
}

#[test]
fn two_owned_registrations_share_hub_and_invoke_original_exactly_once() {
    CALLBACK_A_CALLS.store(0, Ordering::SeqCst);
    CALLBACK_B_CALLS.store(0, Ordering::SeqCst);
    let mut original_calls = 0usize;

    let hub = OwnedTickHub::new(profile::RVA_SCRIPT_TICK);
    let reg_a = TickRegistration::attach_to_hub(&hub, callback_a).expect("first attach");
    let reg_b = TickRegistration::attach_to_hub(&hub, callback_b).expect("second attach");

    let proof = ScriptContextProof {
        script_thread_addr: 0x0000_0001_2000_0000,
        vm_state: 1,
        frame_stack_valid: true,
        tls_valid: true,
    };

    hub.dispatch_visit(proof, 100, |_thread| {
        original_calls += 1;
    });

    assert_eq!(CALLBACK_A_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLBACK_B_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(original_calls, 1);

    // Dropping one registration leaves the other active and still calls original once.
    drop(reg_a);
    hub.dispatch_visit(proof, 116, |_thread| {
        original_calls += 1;
    });
    assert_eq!(CALLBACK_A_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(CALLBACK_B_CALLS.load(Ordering::SeqCst), 2);
    assert_eq!(original_calls, 2);
    drop(reg_b);
}

#[test]
fn invalid_script_context_skips_callbacks_but_runs_original() {
    CALLBACK_BAD_CALLS.store(0, Ordering::SeqCst);
    let mut original_calls = 0usize;

    let hub = OwnedTickHub::new(profile::RVA_SCRIPT_TICK);
    let _reg = TickRegistration::attach_to_hub(&hub, callback_bad).unwrap();

    // Bad vm_state (not 1), invalid frame stack, or invalid TLS must refuse GameContext creation.
    let bad_proofs = [
        ScriptContextProof {
            script_thread_addr: 0,
            vm_state: 1,
            frame_stack_valid: true,
            tls_valid: true,
        },
        ScriptContextProof {
            script_thread_addr: 0x1000,
            vm_state: 0,
            frame_stack_valid: true,
            tls_valid: true,
        },
        ScriptContextProof {
            script_thread_addr: 0x1000,
            vm_state: 1,
            frame_stack_valid: false,
            tls_valid: true,
        },
        ScriptContextProof {
            script_thread_addr: 0x1000,
            vm_state: 1,
            frame_stack_valid: true,
            tls_valid: false,
        },
    ];

    for proof in bad_proofs {
        hub.dispatch_visit(proof, 200, |_| {
            original_calls += 1;
        });
    }

    assert_eq!(CALLBACK_BAD_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(original_calls, 4);
}

#[test]
fn recursive_reentry_does_not_reenter_mod_callbacks() {
    static REENTRANT_HUB_ADDR: AtomicUsize = AtomicUsize::new(0);
    static OUTER_COUNT: AtomicUsize = AtomicUsize::new(0);
    static ORIG_COUNT: AtomicUsize = AtomicUsize::new(0);

    fn reentrant_cb(_ctx: GameContext) {
        OUTER_COUNT.fetch_add(1, Ordering::SeqCst);
        let ptr = REENTRANT_HUB_ADDR.load(Ordering::SeqCst) as *const OwnedTickHub;
        assert!(!ptr.is_null());
        let proof = ScriptContextProof {
            script_thread_addr: 0x2000,
            vm_state: 1,
            frame_stack_valid: true,
            tls_valid: true,
        };
        // SAFETY: `hub` lives for the entire test function.
        unsafe {
            (*ptr).dispatch_visit(proof, 300, |_| {
                ORIG_COUNT.fetch_add(1, Ordering::SeqCst);
            });
        }
    }

    OUTER_COUNT.store(0, Ordering::SeqCst);
    ORIG_COUNT.store(0, Ordering::SeqCst);

    let hub = OwnedTickHub::new(profile::RVA_SCRIPT_TICK);
    REENTRANT_HUB_ADDR.store(&hub as *const OwnedTickHub as usize, Ordering::SeqCst);
    let _reg = TickRegistration::attach_to_hub(&hub, reentrant_cb).unwrap();

    let proof = ScriptContextProof {
        script_thread_addr: 0x2000,
        vm_state: 1,
        frame_stack_valid: true,
        tls_valid: true,
    };
    hub.dispatch_visit(proof, 300, |_| {
        ORIG_COUNT.fetch_add(1, Ordering::SeqCst);
    });

    REENTRANT_HUB_ADDR.store(0, Ordering::SeqCst);
    // Callback runs once (outer), NOT recursively; original runs for both inner and outer calls.
    assert_eq!(OUTER_COUNT.load(Ordering::SeqCst), 1);
    assert_eq!(ORIG_COUNT.load(Ordering::SeqCst), 2);
}

#[test]
fn watchdog_fails_open_on_tick_stall_or_excessive_faults() {
    let mut wd = TickWatchdog::new(WatchdogConfig {
        stall_timeout_ms: 5_000,
        max_consecutive_faults: 3,
    });
    assert!(!wd.is_failed_open());

    wd.record_tick(1_000);
    assert!(!wd.check_stalled(5_999));
    assert!(wd.check_stalled(6_001));
    assert!(wd.is_failed_open());

    // Separate watchdog trips after max consecutive faults.
    let mut wd2 = TickWatchdog::new(WatchdogConfig {
        stall_timeout_ms: 5_000,
        max_consecutive_faults: 2,
    });
    wd2.record_fault();
    assert!(!wd2.is_failed_open());
    wd2.record_fault();
    assert!(wd2.is_failed_open());
}

#[test]
fn hub_rejects_registration_beyond_capacity() {
    let hub = OwnedTickHub::new(profile::RVA_SCRIPT_TICK);
    let mut regs = Vec::new();
    for _ in 0..OwnedTickHub::MAX_SLOTS {
        regs.push(TickRegistration::attach_to_hub(&hub, callback_a).unwrap());
    }
    let err = TickRegistration::attach_to_hub(&hub, callback_b).unwrap_err();
    assert_eq!(err, HookError::ChainFull);
}
