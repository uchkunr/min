use base64::prelude::*;
use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    const ICON: &str = "assets/min-orca.ico";
    println!("cargo:rerun-if-changed={ICON}");

    // Reuse one HiDPI frame without shipping a runtime image decoder.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icons = ico::IconDir::read(fs::File::open(ICON)?)?;
    let logo = icons
        .entries()
        .iter()
        .find(|e| e.width() == 128 && e.height() == 128 && e.is_png())
        .expect("app icon must contain a 128px PNG");
    fs::write(out.join("logo.b64"), BASE64_STANDARD.encode(logo.data()))?;

    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon(ICON)
        .compile()?;

    #[cfg(not(windows))]
    fs::write(out.join("logo.rgba"), logo.decode()?.rgba_data())?;

    Ok(())
}
