use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // 64 px RGBA for the window and tray. Embed the same mark as a Windows icon.
    let mut rgba = Vec::new();
    for y in 0..64 {
        for x in 0..64 {
            let mut sum = [0u32; 4];
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = x as f32 + sx as f32 / 4.;
                    let y = y as f32 + sy as f32 / 4.;
                    let r = ((x - 32.).abs() - 15.)
                        .max(0.)
                        .hypot(((y - 32.).abs() - 15.).max(0.));
                    if r > 16. {
                        continue;
                    }
                    let t = (x + y) / 128.;
                    let on = [5., 12., 18., 10., 5.].iter().enumerate().any(|(i, h)| {
                        (x - (12. + 10. * i as f32)).hypot(((y - 32.).abs() - h).max(0.)) < 3.5
                    });
                    let color = if on {
                        [242, 255, 255, 255]
                    } else {
                        [(44. + 120. * t) as u32, (205. - 129. * t) as u32, 218, 255]
                    };
                    for i in 0..4 {
                        sum[i] += color[i]
                    }
                }
            }
            rgba.extend(sum.map(|c| (c / 16) as u8));
        }
    }
    fs::write(dir.join("icon.rgba"), &rgba).unwrap();
    let mut ico = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for n in [
        40u32 + 64 * 64 * 4 + 512,
        22,
        40,
        64,
        128,
        0x00200001,
        0,
        64 * 64 * 4,
        0,
        0,
        0,
        0,
    ] {
        ico.extend(n.to_le_bytes());
    }
    for row in rgba.as_chunks::<256>().0.iter().rev() {
        for p in row.as_chunks::<4>().0 {
            ico.extend([p[2], p[1], p[0], p[3]])
        }
    }
    ico.extend([0; 512]);
    let path = dir.join("swarlipi.ico");
    fs::write(&path, ico).unwrap();
    tauri_winres::WindowsResource::new()
        .set_icon(path.to_str().unwrap())
        .set("ProductName", "SwarLipi")
        .set("FileDescription", "SwarLipi • Offline dictation")
        .compile()
        .unwrap();
}
