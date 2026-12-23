//! Gives the program its icon and version, and compiles every wallpaper while Glimt is built. Some take four seconds, and nobody should wait for that when they choose one.
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows::Win32::Graphics::Direct3D::{D3D_SHADER_MACRO, Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile}, ID3DBlob};
use windows::core::{PCSTR, s};

pub fn compile(source: &str, scene: usize, entry: PCSTR, target: PCSTR) -> Vec<u8> {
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
    file.extend(resource(16, 1, &version(env!("CARGO_PKG_VERSION"))));
    file
}

/// Who made the program and which version it is, as Windows shows it in the file's properties.
/// A program without it looks like something thrown together, which makes virus scanners wary.
fn version(version: &str) -> Vec<u8> {
    // A block of the resource: its length, the length of its value, whether that is text, its name, the value and the blocks in it, each on four bytes.
    fn block(name: &str, value: &[u8], text: bool, inner: &[Vec<u8>]) -> Vec<u8> {
        let pad = |out: &mut Vec<u8>| out.resize(out.len().next_multiple_of(4), 0);
        let mut out = vec![0; 6];
        out.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        pad(&mut out);
        out.extend(value);
        for block in inner {
            pad(&mut out);
            out.extend(block);
        }
        let size = if text { value.len() / 2 } else { value.len() };
        let head = [out.len() as u16, size as u16, text as u16].map(u16::to_le_bytes).concat();
        out[..6].copy_from_slice(&head);
        out
    }
    let text = |s: &str| s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let parts: Vec<u32> = version.split('.').map(|n| n.parse().unwrap()).collect();
    let (high, low) = (parts[0] << 16 | parts[1], parts[2] << 16);
    // VS_FIXEDFILEINFO: signature, structure version, file and product version, flags mask and flags, for Windows NT, an application.
    let fixed: Vec<u8> = [0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|n: &u32| n.to_le_bytes()).collect();
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", "Glimt"),
        ("FileDescription", "Glimt desktop for Windows"),
        ("FileVersion", version),
        ("InternalName", "glimt"),
        ("LegalCopyright", "PolyForm Noncommercial License 1.0.0"),
        ("OriginalFilename", "Glimt.exe"),
        ("ProductName", "Glimt"),
        ("ProductVersion", version),
    ]
    .iter()
    .map(|(name, value)| block(name, &text(value), true, &[]))
    .collect();
    let table = block("040904B0", &[], true, &strings); // English, Unicode
    let translation = block("Translation", &[0x09, 0x04, 0xB0, 0x04], false, &[]);
    block("VS_VERSION_INFO", &fixed, false, &[block("StringFileInfo", &[], true, &[table]), block("VarFileInfo", &[], true, &[translation])])
}

fn main() {
    println!("cargo:rerun-if-changed=bilder/glimt.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/wallpaper.hlsl");
    println!("cargo:rerun-if-changed=src/flight.hlsl");
    println!("cargo:rerun-if-changed=src/lens.hlsl");
    let source = std::fs::read_to_string("src/wallpaper.hlsl").unwrap();
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{out}/icon.res"), icon(&std::fs::read("bilder/glimt.ico").unwrap())).unwrap();
    println!("cargo:rustc-link-arg-bins={out}/icon.res");
    // The parts of Windows are only taken from System32, never from beside Glimt, which often lies among the downloads.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // An N edition of Windows comes without the library that plays films. Glimt starts there too, as it is first fetched when a film is opened, see `Film::open`.
    println!("cargo:rustc-link-arg-bins=/DELAYLOAD:mfplat.dll");
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    let scenes = (0..).take_while(|n| source.lines().any(|line| line.trim_end().ends_with(&format!("if SCENE == {n}")))).count();
    // Six at a time, for all at once took 3 GB of memory. The last ones first: the stills stand there and take the longest.
    let taken = AtomicUsize::new(0);
    std::thread::scope(|all| (0..6).for_each(|_| {
        all.spawn(|| while let Some(scene) = scenes.checked_sub(1 + taken.fetch_add(1, Relaxed)) {
            for (name, entry, target) in [("corners", s!("corners"), s!("vs_4_0")), ("picture", s!("picture"), s!("ps_4_0")), ("stir", s!("stir"), s!("ps_4_0"))] {
                std::fs::write(format!("{out}/{name}-{scene}"), compile(&source, scene, entry, target)).unwrap();
            }
        });
    }));
    println!("cargo:rerun-if-changed=src/stage.hlsl");
    let stage = std::fs::read_to_string("src/stage.hlsl").unwrap();
    for (name, entry, target) in [("corners", s!("corners"), s!("vs_4_0")), ("picture", s!("picture"), s!("ps_4_0"))] {
        std::fs::write(format!("{out}/stage-{name}"), compile(&stage, 0, entry, target)).unwrap();
    }
    let flight = std::fs::read_to_string("src/flight.hlsl").unwrap();
    for (name, entry, target) in [("corners", s!("corners"), s!("vs_4_0")), ("picture", s!("picture"), s!("ps_4_0"))] {
        std::fs::write(format!("{out}/flight-{name}"), compile(&flight, 0, entry, target)).unwrap();
    }
    let lens = std::fs::read_to_string("src/lens.hlsl").unwrap();
    for (name, entry, target) in [("corners", s!("corners"), s!("vs_4_0")), ("copy", s!("copy"), s!("ps_4_0")), ("soften", s!("soften"), s!("ps_4_0")), ("glass", s!("glass"), s!("ps_4_0"))] {
        std::fs::write(format!("{out}/lens-{name}"), compile(&lens, 0, entry, target)).unwrap();
    }
    // [corners, picture, stir] of every scene
    let list: String = (0..scenes).map(|n| format!("[{}],", ["corners", "picture", "stir"].map(|name| format!("include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}-{n}\"))")).join(","))).collect();
    std::fs::write(format!("{out}/scenes.rs"), format!("[{list}]")).unwrap();
}
