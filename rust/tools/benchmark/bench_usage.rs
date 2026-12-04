//! CPU and peak RSS for the benchmark binaries, the twin of `tools/benchmark/Usage.java`.
//!
//! Both sides read the same Linux counters, so the two columns are one measurement: process CPU
//! (user + sys, every thread) from `/proc/self/stat`, and the resident high-water mark from
//! `/proc/self/status` after resetting it through `/proc/self/clear_refs`. On macOS, getrusage and the
//! per-interval peak physical footprint stand in for them (see `mac` below).

/// What the timed runs of one operation cost, summed over the runs (CPU) or maxed (RSS).
#[derive(Debug, Default)]
pub struct Usage {
    pub cpu_secs: f64,
    pub peak_rss_kb: u64,
}

#[cfg(not(target_os = "macos"))]
fn cpu_secs() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    // The command name can hold spaces; the fields after its closing parenthesis cannot.
    let fields: Vec<&str> = stat
        .rsplit_once(')')
        .map_or("", |(_, rest)| rest)
        .split_whitespace()
        .collect();
    // utime and stime are fields 14 and 15 of the whole line, 12 and 13 after the name.
    let ticks: u64 = [11, 12]
        .iter()
        .filter_map(|&i| fields.get(i).and_then(|f| f.parse::<u64>().ok()))
        .sum();
    ticks as f64 / 100.0 // shortcut: assumes CLK_TCK = 100, which every Linux build here has
}

#[cfg(not(target_os = "macos"))]
fn hwm_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap_or(0)
}

#[cfg(not(target_os = "macos"))]
fn reset_hwm() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

// macOS has no /proc: CPU from getrusage, and the peak from the per-interval physical footprint
// (`ri_interval_max_phys_footprint`), which `proc_reset_footprint_interval` restarts from the current
// footprint, as clear_refs restarts VmHWM from the current RSS. `/usr/bin/time -l` reports the same
// footprint over the whole process.
#[cfg(target_os = "macos")]
mod mac {
    extern "C" {
        fn getrusage(who: i32, usage: *mut [i64; 18]) -> i32;
        fn getpid() -> i32;
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut [u64; 64]) -> i32;
        fn proc_reset_footprint_interval(pid: i32) -> i32;
    }

    pub fn cpu_secs() -> f64 {
        let mut r = [0i64; 18];
        // SAFETY: `struct rusage` is 144 bytes; the buffer is 144.
        unsafe { getrusage(0, &mut r) };
        // Two `timeval`s, each an i64 of seconds and an i32 of microseconds, padded to 16 bytes.
        let tv = |i: usize| r[i] as f64 + (r[i + 1] as u32 as f64) / 1e6;
        tv(0) + tv(2)
    }

    pub fn hwm_kb() -> u64 {
        let mut ri = [0u64; 64];
        // SAFETY: `rusage_info_v4` is 296 bytes; the buffer is 512.
        unsafe { proc_pid_rusage(getpid(), 4, &mut ri) };
        // `ri_interval_max_phys_footprint`, at byte 280 of `rusage_info_v4`.
        ri[35] / 1024
    }

    pub fn reset_hwm() {
        // SAFETY: a plain syscall wrapper on this process.
        unsafe { proc_reset_footprint_interval(getpid()) };
    }
}
#[cfg(target_os = "macos")]
use mac::{cpu_secs, hwm_kb, reset_hwm};

impl Usage {
    /// Resets the high-water mark and answers the CPU so far; pass it to [`Usage::end`].
    pub fn begin() -> f64 {
        reset_hwm();
        cpu_secs()
    }

    pub fn end(&mut self, began: f64) {
        self.cpu_secs += cpu_secs() - began;
        self.peak_rss_kb = self.peak_rss_kb.max(hwm_kb());
    }

    /// The line the runner reads: `rust_<op>_usage cpu_secs=<per run> peak_rss_kb=<max>`.
    pub fn print(&self, name: &str, reps: usize) {
        println!(
            "rust_{name}_usage cpu_secs={:.3} peak_rss_kb={}",
            self.cpu_secs / reps.max(1) as f64,
            self.peak_rss_kb
        );
    }
}
