//! Supervised Pod 4 rehearsal. See docs/notes/frankless-test.md.
#[cfg(target_os = "linux")]
mod pod;

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    pod::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("Requires the Linux hub");
}
