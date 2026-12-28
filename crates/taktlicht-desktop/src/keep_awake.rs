//! Prevents display sleep and screensaver activation while visuals are running.
//!
//! On macOS, spawns `/usr/bin/caffeinate -di -w <pid>`:
//! - `-d`: prevents the display from sleeping (which also prevents the macOS screensaver from activating).
//! - `-i`: prevents the system from idle sleeping.
//! - `-w <pid>`: ties the assertion to Taktlicht's own PID so macOS automatically releases it even if
//!   Taktlicht exits abnormally (`SIGKILL`/crash).
//!
//! Dropping `KeepAwakeGuard` also terminates and reaps the `caffeinate` child immediately on normal exit.

#[cfg(target_os = "macos")]
mod imp {
    use std::process::{Child, Command, Stdio};

    const CAFFEINATE_BIN: &str = "/usr/bin/caffeinate";

    pub struct KeepAwakeGuard {
        child: Option<Child>,
    }

    pub(crate) fn caffeinate_args(pid: u32) -> [String; 3] {
        ["-di".to_string(), "-w".to_string(), pid.to_string()]
    }

    impl KeepAwakeGuard {
        pub fn start() -> Option<Self> {
            let args = caffeinate_args(std::process::id());
            match Command::new(CAFFEINATE_BIN)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(child) => Some(Self { child: Some(child) }),
                Err(err) => {
                    eprintln!("Taktlicht keep-awake warning: failed spawning caffeinate: {err}");
                    None
                }
            }
        }
    }

    impl Drop for KeepAwakeGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub struct KeepAwakeGuard;

    impl KeepAwakeGuard {
        pub fn start() -> Option<Self> {
            None
        }
    }
}

pub use imp::KeepAwakeGuard;

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::KeepAwakeGuard;
    use super::imp::caffeinate_args;

    #[test]
    fn caffeinate_args_prevent_display_and_idle_sleep_tied_to_pid() {
        assert_eq!(caffeinate_args(4242), ["-di", "-w", "4242"]);
    }

    #[test]
    fn keep_awake_guard_starts_and_drops_cleanly_on_macos() {
        let guard = KeepAwakeGuard::start();
        assert!(
            guard.is_some(),
            "expected /usr/bin/caffeinate to spawn on macOS"
        );
        drop(guard);
    }
}
