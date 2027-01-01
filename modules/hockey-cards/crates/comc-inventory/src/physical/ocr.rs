use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub(super) fn read(jpeg: &[u8]) -> Result<String, &'static str> {
    let failed = "Could not read this screenshot. Search the catalogue to match it manually.";
    let mut input = tempfile::NamedTempFile::new().map_err(|_| failed)?;
    input.write_all(jpeg).map_err(|_| failed)?;
    let output = tempfile::tempfile().map_err(|_| failed)?;
    let mut child = Command::new("tesseract")
        .arg(input.path())
        .args(["stdout", "--psm", "11"])
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(|_| failed)?)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                "Screenshot recognition requires Tesseract on the Ubuntu host. You can search the catalogue manually."
            } else {
                failed
            }
        })?;
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(failed),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed);
            }
        }
    }
    use std::io::{Seek, SeekFrom};
    let mut output = output;
    output.seek(SeekFrom::Start(0)).map_err(|_| failed)?;
    let mut text = String::new();
    output
        .take(4096)
        .read_to_string(&mut text)
        .map_err(|_| failed)?;
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}
