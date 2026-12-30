use std::{env, path::PathBuf};

fn main() {
    // Only embed the web-sized image in the CLI and the mobile server.
    const SOURCE: &str = "../../icon.png";
    println!("cargo:rerun-if-changed={SOURCE}");
    let icon = image::open(SOURCE).expect("read the project icon.png");
    assert_eq!(icon.width(), icon.height(), "icon.png must be square");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    icon.thumbnail_exact(180, 180)
        .save(out.join("icon.png"))
        .expect("write the web icon");
}
