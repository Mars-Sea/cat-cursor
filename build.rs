//! Embeds `assets/icon/app.ico` as the Windows executable icon resource when
//! building for Windows (both MSVC x64/ARM64 and mingw-w64 GNU targets).

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("assets").join("icon").join("app.ico");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        let res_path = out_dir.join("pawcursor.res");
        let ico = fs::read(&ico_path).expect("assets/icon/app.ico must exist");
        let res = build_win32_res(&ico).expect("valid assets/icon/app.ico");
        fs::write(&res_path, res).expect("write pawcursor.res");
        println!("cargo:rustc-link-arg-bin=cat-cursor={}", res_path.display());
    } else if target_env == "gnu" {
        let rc_path = out_dir.join("pawcursor.rc");
        let obj_path = out_dir.join("pawcursor-res.o");
        let escaped = ico_path.to_string_lossy().replace('\\', "/");
        fs::write(&rc_path, format!("1 ICON \"{escaped}\"\n")).expect("write pawcursor.rc");

        let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".into());
        let candidates = [
            format!("{arch}-w64-mingw32-windres"),
            "x86_64-w64-mingw32-windres".into(),
            "windres".into(),
        ];
        let mut built = false;
        for tool in candidates {
            if let Ok(status) = Command::new(&tool)
                .args([rc_path.to_str().unwrap(), "-O", "coff", "-o", obj_path.to_str().unwrap()])
                .status()
                && status.success()
            {
                built = true;
                break;
            }
        }
        if built && Path::new(&obj_path).exists() {
            println!("cargo:rustc-link-arg-bin=cat-cursor={}", obj_path.display());
        } else {
            println!("cargo:warning=windres not found; Windows GNU binary built without embedded icon");
        }
    }
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn write_resource(out: &mut Vec<u8>, type_id: u16, name_id: u16, data: &[u8]) {
    // Win32 RESOURCEHEADER (32 bytes when TYPE and NAME are numeric ordinals)
    push_u32(out, data.len() as u32); // DataSize
    push_u32(out, 32); // HeaderSize
    push_u16(out, 0xFFFF); // TYPE ordinal marker
    push_u16(out, type_id);
    push_u16(out, 0xFFFF); // NAME ordinal marker
    push_u16(out, name_id);
    push_u32(out, 0); // DataVersion
    push_u16(out, 0x1030); // MemoryFlags: MOVEABLE | PURE | DISCARDABLE
    push_u16(out, 0x0409); // LanguageId: en-US
    push_u32(out, 0); // Version
    push_u32(out, 0); // Characteristics
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// Converts a standard `.ico` file directly into a Win32 `.res` binary file
/// containing `RT_ICON` (type 3) entries and an `RT_GROUP_ICON` (type 14) header.
fn build_win32_res(ico: &[u8]) -> Result<Vec<u8>, String> {
    if ico.len() < 6 {
        return Err("ICO too short".into());
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let ico_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if reserved != 0 || ico_type != 1 || count == 0 {
        return Err("invalid ICO header".into());
    }
    if ico.len() < 6 + count * 16 {
        return Err("ICO directory truncated".into());
    }

    let mut res = Vec::with_capacity(ico.len() + 256);
    // Required 32-byte null resource header for 32-bit .RES files
    push_u32(&mut res, 0); // DataSize
    push_u32(&mut res, 32); // HeaderSize
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0);
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0);
    push_u32(&mut res, 0);
    push_u16(&mut res, 0);
    push_u16(&mut res, 0);
    push_u32(&mut res, 0);
    push_u32(&mut res, 0);

    // GRPICONDIR payload for RT_GROUP_ICON
    let mut group = Vec::with_capacity(6 + count * 14);
    push_u16(&mut group, 0); // idReserved
    push_u16(&mut group, 1); // idType = ICO
    push_u16(&mut group, count as u16);

    for i in 0..count {
        let off = 6 + i * 16;
        let entry = &ico[off..off + 16];
        let img_size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let img_offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        if img_offset + img_size > ico.len() {
            return Err(format!("ICO entry {i} out of bounds"));
        }
        let icon_id = (i + 1) as u16;
        write_resource(&mut res, 3 /* RT_ICON */, icon_id, &ico[img_offset..img_offset + img_size]);

        // GRPICONDIRENTRY = first 12 bytes of ICONDIRENTRY + u16 nID
        group.extend_from_slice(&entry[0..12]);
        push_u16(&mut group, icon_id);
    }

    write_resource(&mut res, 14 /* RT_GROUP_ICON */, 1, &group);
    Ok(res)
}
