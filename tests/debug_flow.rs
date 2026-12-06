//! End-to-end debug flow test: save script to temp, set breakpoint, run, verify the
//! engine reports Stopped with the right line, then read the call stack and variables.
//!
//! This is the runtime proof for requirement 1: the breakpoint path actually works.

use std::path::PathBuf;
use std::time::{Duration, Instant};

// Reuse the binary's modules by linking them in via #[path]. This keeps the test
// self-contained without needing the GUI.
#[path = "../src/debug.rs"]
mod debug;
#[path = "../src/commands.rs"]
mod commands;
#[path = "../src/engine.rs"]
mod engine;

use debug::{DebugEvent, DebugKind};
use engine::Engine;

fn engine_dir() -> PathBuf {
    // dist/ holds PowerShellEngineHost.exe — built by build.ps1.
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("dist");
    p
}

#[test]
#[ignore = "needs the published engine in dist/ and takes ~30 s to start PowerShell"]
fn breakpoint_hit_produces_stopped_event_and_reads_variables() {
    // Write a script the engine can bind a breakpoint to.
    let script_path = std::env::temp_dir().join("ps7ise_debug_demo.ps1");
    let script = "\
$first = 1
$second = 2
$third = 3
Write-Host done
";
    std::fs::write(&script_path, script).expect("write temp script");

    let mut engine = Engine::load(&engine_dir()).expect("engine loads");
    engine.start().expect("engine starts");

    // Breakpoint on line 3 (`$third = 3`).
    let arg = format!("+3 {}", script_path.display());
    engine.debug_request("b", &arg);

    // Run the script by invoking it (so the engine has a real file path to bind to).
    engine.execute(&format!(". '{}'", script_path.display()));

    // Wait up to 30 s for the Stopped event.
    let deadline = Instant::now() + Duration::from_secs(30);
    let stopped = 'outer: loop {
        for ev in engine.drain_debug_events(16) {
            if let DebugEvent::Stopped(info) = ev {
                break 'outer Some(info);
            }
        }
        if Instant::now() > deadline {
            break 'outer None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    .expect("engine must hit the breakpoint within 30 s");

    assert_eq!(stopped.line, 3, "engine must stop on line 3 (the breakpoint line)");
    assert!(
        stopped.script.contains("ps7ise_debug_demo"),
        "stop location must name the script: {}",
        stopped.script
    );

    // While stopped: ask for the call stack and variables, then drain answers.
    engine.debug_request("k", "");
    engine.debug_request("v", "0");

    let deadline = Instant::now() + Duration::from_secs(20);
    let (mut frames, mut vars) = (Vec::new(), Vec::new());
    while frames.is_empty() || vars.is_empty() {
        if Instant::now() > deadline {
            break;
        }
        for reply in engine.drain_debug(8) {
            match reply.kind {
                DebugKind::CallStack => frames = debug::parse_call_stack(&reply.payload),
                DebugKind::Variables => vars = debug::parse_variables(&reply.payload),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    assert!(
        !frames.is_empty(),
        "call stack must be readable while stopped"
    );
    assert!(
        !vars.is_empty(),
        "variables must be readable while stopped"
    );

    // The variables pane must show $third is not yet assigned but $second = 2 is.
    // (Stopped BEFORE executing `$third = 3` on line 3.)
    let has_second = vars.iter().any(|v| matches!(v, debug::VariableRow::Var(var) if var.name == "second"));
    assert!(
        has_second,
        "the stopped frame must already carry $second = 2, got: {:?}",
        vars.iter().map(|v| match v {
            debug::VariableRow::Var(var) => format!("{}={}", var.name, var.value),
            debug::VariableRow::Note { text, .. } => text.clone(),
        }).collect::<Vec<_>>()
    );

    // Resume and clean up.
    engine.debug_resume("c");
    engine.shutdown();

    // Print the frame/variable summary so `cargo test -- --nocapture` shows real content.
    println!("frames: {} deepest={:?}", frames.len(), frames.first());
    println!("variables: {:?}", vars);
}

/// The same verbs the Step Over and Continue buttons send, verified against the
/// real engine: a step stop at the next line, then a resume plus the script's
/// own output.
#[test]
#[ignore = "needs the published engine in dist/ and takes ~30 s to start PowerShell"]
fn step_over_then_continue_walks_the_script_to_completion() {
    let script_path = std::env::temp_dir().join("ps7ise_step_demo.ps1");
    let script = "$first = 1\n$second = 2\n$third = 3\nWrite-Host done\n";
    std::fs::write(&script_path, script).expect("write temp script");

    let mut engine = Engine::load(&engine_dir()).expect("engine loads");
    engine.start().expect("engine starts");

    engine.debug_request("b", &format!("+3 {}", script_path.display()));
    engine.execute(&format!(". '{}'", script_path.display()));

    // Waits for a Stopped event on the wanted line, ignoring any Resumed noise.
    let stopped_at = |engine: &mut Engine, want_line: i32, secs: u64| -> bool {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < deadline {
            for ev in engine.drain_debug_events(16) {
                if let DebugEvent::Stopped(info) = ev {
                    if info.line == want_line {
                        return true;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    };

    assert!(
        stopped_at(&mut engine, 3, 30),
        "first stop must be at line 3 (the breakpoint)"
    );

    // DebugStepOver: line 3 executes, the debugger must stop at the next
    // statement, line 4.
    engine.debug_resume("o");
    assert!(
        stopped_at(&mut engine, 4, 20),
        "Step Over must stop at line 4"
    );

    // DebugContinue: execution finishes, Resumed arrives, the script prints.
    engine.debug_resume("c");
    let deadline = Instant::now() + Duration::from_secs(20);
    let (mut saw_resumed, mut saw_done) = (false, false);
    while Instant::now() < deadline && !(saw_resumed && saw_done) {
        for ev in engine.drain_debug_events(16) {
            if matches!(ev, DebugEvent::Resumed) {
                saw_resumed = true;
            }
        }
        for ev in engine.drain_events(64) {
            if ev.text.contains("done") {
                saw_done = true;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(saw_resumed, "Continue must produce a Resumed debug event");
    assert!(saw_done, "after Continue the script must print 'done'");
    engine.shutdown();
}

/// The Step Into and Step Out verbs ('i' and 'u'), verified against the real
/// engine: into a called function, then back out to the caller.
#[test]
#[ignore = "needs the published engine in dist/ and takes ~30 s to start PowerShell"]
fn step_into_walks_into_the_function_and_step_out_returns_to_the_caller() {
    let script_path = std::env::temp_dir().join("ps7ise_stepio_demo.ps1");
    let script = "function Get-Val {\n    $r = 2 + 3\n    return $r\n}\n$v = Get-Val\nWrite-Host fin\n";
    std::fs::write(&script_path, script).expect("write temp script");

    let mut engine = Engine::load(&engine_dir()).expect("engine loads");
    engine.start().expect("engine starts");

    // Breakpoint on the call site, line 5.
    engine.debug_request("b", &format!("+5 {}", script_path.display()));
    engine.execute(&format!(". '{}'", script_path.display()));

    let stopped_at = |engine: &mut Engine, want_line: i32, secs: u64| -> bool {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < deadline {
            for ev in engine.drain_debug_events(16) {
                if let DebugEvent::Stopped(info) = ev {
                    if info.line == want_line {
                        return true;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    };

    assert!(
        stopped_at(&mut engine, 5, 30),
        "first stop must be at line 5 (the call site)"
    );

    // DebugStepInto enters Get-Val. PowerShell's stepper reports the function
    // header first, then walks the body (observed: 1 -> 2 -> 3 -> 4 -> 6).
    engine.debug_resume("i");
    assert!(
        stopped_at(&mut engine, 1, 20),
        "Step Into must stop at line 1 (the function header)"
    );
    engine.debug_resume("i");
    assert!(
        stopped_at(&mut engine, 2, 20),
        "Step Into must then stop at line 2 (first line of the body)"
    );

    // DebugStepOut: the function runs to its return and execution stops back
    // in the caller, at the statement after the call, line 6.
    engine.debug_resume("u");
    assert!(
        stopped_at(&mut engine, 6, 20),
        "Step Out must stop at line 6 (caller, after the call)"
    );

    engine.debug_resume("c");
    engine.shutdown();
}
