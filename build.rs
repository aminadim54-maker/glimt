//! Gives the program its icon, and compiles every wallpaper while Glimt is built. Some take four seconds, and nobody should wait for that when they choose one.
use std::ffi::c_void;
use windows::Win32::Graphics::Direct3D::{D3D_SHADER_MACRO, Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile}, ID3DBlob};
use windows::core::{PCSTR, s};

fn compile(source: &str, scene: usize, entry: PCSTR, target: PCSTR) -> Vec<u8> {
    let number = format!("{scene}\0");
    let names = [D3D_SHADER_MACRO { Name: s!("SCENE"), Definition: PCSTR(number.as_ptr()) }, D3D_SHADER_MACRO::default()];
    let (mut code, mut errors) = (None, None);
    // SAFETY: the source and the names live through the call, and a blob is read only within its size.
    unsafe {
        let result = D3DCompile(source.as_ptr() as *const c_void, source.len(), None, Some(names.as_ptr()), None, entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut errors));
        let bytes = |blob: &ID3DBlob| std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()).to_vec();
        match (result, &code) {
            (Ok(()), Some(code)) => bytes(code),
            (result, _) => panic!("scene {scene}: {result:?}\n{}", errors.as_ref().map(|e| String::from_utf8_lossy(&bytes(e)).into_owned()).unwrap_or_default()),
        }
    }
}

/// The icon of the program as a resource file, which the linker takes as it is. The .ico has its list first and then the pictures.
fn icon(ico: &[u8]) -> Vec<u8> {
    const ICON: u16 = 3;
    const GROUP: u16 = 14;
    let resource = |kind: u16, name: u16, data: &[u8]| {
        let mut out: Vec<u8> = [data.len() as u32, 32].iter().flat_map(|n| n.to_le_bytes()).collect();
        out.extend([0xFFFF, kind, 0xFFFF, name, 0, 0, 0, 0, 0, 0, 0, 0].iter().flat_map(|n: &u16| n.to_le_bytes()));
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
        out
    };
    let number = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let (mut file, mut group) = (resource(0, 0, &[]), ico[..6].to_vec());
    for (entry, name) in ico[6..].chunks(16).zip(1..=u16::from_le_bytes([ico[4], ico[5]])) {
        let at = 6 + 16 * (name as usize - 1);
        let (size, start) = (number(at + 8), number(at + 12));
        file.extend(resource(ICON, name, &ico[start..start + size]));
        group.extend(&entry[..12]);
        group.extend(name.to_le_bytes());
    }
    file.extend(resource(GROUP, 1, &group));
    file
}

fn main() {
    println!("cargo:rerun-if-changed=bilder/glimt.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/wallpaper.hlsl");
    let source = std::fs::read_to_string("src/wallpaper.hlsl").unwrap();
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{out}/icon.res"), icon(&std::fs::read("bilder/glimt.ico").unwrap())).unwrap();
    println!("cargo:rustc-link-arg-bins={out}/icon.res");
    let scenes = (0..).take_while(|n| source.lines().any(|line| line.trim_end().ends_with(&format!("if SCENE == {n}")))).count();
    std::thread::scope(|all| (0..scenes).for_each(|scene| {
        let (source, out) = (&source, &out);
        all.spawn(move || for (name, entry, target) in [("corners", s!("corners"), s!("vs_4_0")), ("picture", s!("picture"), s!("ps_4_0")), ("stir", s!("stir"), s!("ps_4_0"))] {
            std::fs::write(format!("{out}/{name}-{scene}"), compile(source, scene, entry, target)).unwrap();
        });
    }));
    // [corners, picture, stir] of every scene
    let list: String = (0..scenes).map(|n| format!("[{}],", ["corners", "picture", "stir"].map(|name| format!("include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}-{n}\"))")).join(","))).collect();
    std::fs::write(format!("{out}/scenes.rs"), format!("[{list}]")).unwrap();
}
