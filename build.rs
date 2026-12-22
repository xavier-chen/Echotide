use resvg::{tiny_skia, usvg};
use std::{env, fs, path::Path, process::Command};

fn render(image: &usvg::Tree, side: u32) -> tiny_skia::Pixmap {
    let mut pixmap = tiny_skia::Pixmap::new(side, side).unwrap();
    let scale = side as f32 / image.size().width();
    resvg::render(
        image,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
}

fn embed_windows_icon(out: &Path, icon: &usvg::Tree) {
    let png = render(icon, 256).encode_png().unwrap();
    // ICO header followed by one PNG-compressed 256 px entry.
    let mut ico = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    ico.extend((png.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(png);
    fs::write(out.join("mark.ico"), ico).unwrap();
    fs::write(out.join("app.rc"), "1 ICON \"mark.ico\"\n").unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let (tool, args, file) = if msvc {
        (
            "rc.exe",
            &["/nologo", "/foapp.res", "app.rc"][..],
            "app.res",
        )
    } else {
        let tool = if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        };
        (tool, &["app.rc", "-O", "coff", "-o", "app.o"][..], "app.o")
    };
    if Command::new(tool)
        .args(args)
        .current_dir(out)
        .status()
        .is_ok_and(|s| s.success())
    {
        println!(
            "cargo:rustc-link-arg-bin=echotide={}",
            out.join(file).display()
        );
    } else {
        println!("cargo:warning=Could not embed executable icon with {tool}");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=ui");
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon =
        usvg::Tree::from_data(include_bytes!("ui/mark.svg"), &usvg::Options::default()).unwrap();
    let pixmap = render(&icon, 48);
    let bytes: Vec<_> = pixmap
        .pixels()
        .iter()
        .flat_map(|c| {
            let p = c.demultiply();
            [p.red(), p.green(), p.blue(), p.alpha()]
        })
        .collect();
    fs::write(out.join("mark.rgba"), bytes).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        embed_windows_icon(&out, &icon);
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        render(&icon, 1024)
            .save_png(out.join("Echotide.png"))
            .unwrap();
    }
    slint_build::compile("ui/app.slint").unwrap();
}
