#[cfg(unix)]
#[allow(dead_code)]
pub fn send_signal(pid: u32, signal: i32) {
    let result = unsafe { libc::kill(pid as i32, signal) };
    assert_eq!(result, 0, "failed to send signal {signal} to pid {pid}");
}
