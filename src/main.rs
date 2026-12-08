use std::io::Write;

fn main() {
    let output = takequill_core::run(std::env::args().skip(1));
    let mut stdout = std::io::stdout().lock();
    let mut stderr = std::io::stderr().lock();
    let _ = stdout.write_all(output.stdout.as_bytes());
    let _ = stderr.write_all(output.stderr.as_bytes());
    std::process::exit(output.exit_code);
}
