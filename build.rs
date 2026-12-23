// Le icone sono salvate nel repository come testo base64 (assets/*.b64):
// qui vengono decodificate per incorporarle nel programma.
fn decode_b64(s: &str) -> Vec<u8> {
    let mut vals = Vec::new();
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        if chunk.len() >= 2 { out.push((chunk[0] << 2) | (chunk[1] >> 4)); }
        if chunk.len() >= 3 { out.push(((chunk[1] & 0xF) << 4) | (chunk[2] >> 2)); }
        if chunk.len() >= 4 { out.push(((chunk[2] & 0x3) << 6) | chunk[3]); }
    }
    out
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.png.b64");
    println!("cargo:rerun-if-changed=assets/icon.ico.b64");
    println!("cargo:rerun-if-changed=assets/logo.png.b64");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    let png = decode_b64(include_str!("assets/icon.png.b64"));
    std::fs::write(format!("{out_dir}/icon.png"), &png).expect("icona png");
    let logo = decode_b64(include_str!("assets/logo.png.b64"));
    std::fs::write(format!("{out_dir}/logo.png"), &logo).expect("logo png");
    #[cfg(windows)]
    {
        let ico = decode_b64(include_str!("assets/icon.ico.b64"));
        let ico_path = format!("{out_dir}/icon.ico");
        std::fs::write(&ico_path, &ico).expect("icona ico");
        let mut r = winresource::WindowsResource::new();
        r.set_icon(&ico_path);
        r.set("ProductName", "PDF Pro CP");
        r.set("FileDescription", "PDF Pro CP - lettore PDF con editor semplice");
        r.compile().unwrap();
    }
}
