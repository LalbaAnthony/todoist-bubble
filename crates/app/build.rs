//! Embeds the packaged icon (`assets/todoist-bubble.svg`, docs/design.md, Icons) in the Windows
//! executable, where Explorer, the Start menu and the installed apps list show it: the SVG is drawn
//! at the sizes Windows asks for, written as an ICO file, compiled into a resource object by
//! mingw-w64's windres and linked into the binary. Other targets have nothing to embed.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Resolvers, Tree};

const ICON_SVG: &str = "assets/todoist-bubble.svg";
/// The small and large icons at 100 % to 250 % display scaling, and 256 px for Explorer's large
/// views.
const ICON_SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

fn main() -> Result<(), String> {
    println!("cargo:rerun-if-changed={ICON_SVG}");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let out_dir = PathBuf::from(env::var("OUT_DIR").map_err(|err| format!("OUT_DIR: {err}"))?);
    let ico = out_dir.join("todoist-bubble.ico");
    write_ico(Path::new(ICON_SVG), &ico)?;
    let object = out_dir.join("todoist-bubble-icon.o");
    compile_resource(&ico, &out_dir.join("todoist-bubble.rc"), &object)?;
    println!("cargo:rustc-link-arg-bins={}", object.display());
    Ok(())
}

/// Draws `svg` at every size of [`ICON_SIZES`] into the ICO file `ico`.
fn write_ico(svg: &Path, ico: &Path) -> Result<(), String> {
    let data = fs::read(svg).map_err(|err| format!("cannot read {}: {err}", svg.display()))?;
    let tree = Tree::from_data(&data, &Options::default(), &Resolvers::default())
        .map_err(|err| format!("cannot parse {}: {err}", svg.display()))?;
    let images = ICON_SIZES
        .iter()
        .map(|&size| Ok((size, render_png(&tree, size)?)))
        .collect::<Result<Vec<_>, String>>()?;
    fs::write(ico, ico_file(&images))
        .map_err(|err| format!("cannot write {}: {err}", ico.display()))
}

/// The SVG drawn on a `size`-pixel square, as a PNG file.
fn render_png(tree: &Tree, size: u32) -> Result<Vec<u8>, String> {
    let mut pixmap =
        Pixmap::new(size, size).ok_or_else(|| format!("cannot allocate a {size} px image"))?;
    let scale = size as f32 / tree.size().width();
    resvg::render(
        tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|err| format!("cannot encode the {size} px icon: {err}"))
}

/// An ICO file holding PNG images, which Windows reads since Vista: a header, one 16-byte entry
/// per image, then the images.
fn ico_file(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;
    let count = images.len();
    let mut file = Vec::new();
    file.extend_from_slice(&0u16.to_le_bytes());
    // Type 1: icons.
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&(count as u16).to_le_bytes());
    let mut offset = HEADER + ENTRY * count;
    for (size, png) in images {
        // A side of 256 is written 0.
        let side = if *size >= 256 { 0 } else { *size as u8 };
        file.extend_from_slice(&[side, side, 0, 0]);
        // One plane, 32 bits per pixel.
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&32u16.to_le_bytes());
        file.extend_from_slice(&(png.len() as u32).to_le_bytes());
        file.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += png.len();
    }
    for (_, png) in images {
        file.extend_from_slice(png);
    }
    file
}

/// Compiles a resource script naming `ico` as the application icon into the COFF object `object`.
/// windres is `WINDRES` when set, mingw-w64's for the target otherwise.
fn compile_resource(ico: &Path, rc: &Path, object: &Path) -> Result<(), String> {
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        return Err("the icon is embedded for the windows-gnu target only".to_owned());
    }
    // The resource compiler reads forward slashes on every host.
    let ico_path = ico.display().to_string().replace('\\', "/");
    fs::write(rc, format!("1 ICON \"{ico_path}\"\n"))
        .map_err(|err| format!("cannot write {}: {err}", rc.display()))?;
    let windres = match env::var("WINDRES") {
        Ok(windres) => windres,
        Err(_) => {
            let arch = env::var("CARGO_CFG_TARGET_ARCH")
                .map_err(|err| format!("CARGO_CFG_TARGET_ARCH: {err}"))?;
            format!("{arch}-w64-mingw32-windres")
        }
    };
    let status = Command::new(&windres)
        .arg("--input")
        .arg(rc)
        .arg("--output")
        .arg(object)
        .arg("--output-format=coff")
        .status()
        .map_err(|err| format!("cannot run {windres}: {err}"))?;
    if !status.success() {
        return Err(format!("{windres} failed: {status}"));
    }
    Ok(())
}
