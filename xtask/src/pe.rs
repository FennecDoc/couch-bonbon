//! Minimal reader for the DLLs a Windows program imports (normal and delay-loaded), so CI
//! can check that a release `.exe` needs nothing a clean Windows 10 lacks. No Visual
//! Studio tools needed, and it runs (and is tested) on any OS.

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

struct Section {
    va: u32,
    size: u32,
    raw: u32,
}

fn rva_to_offset(sections: &[Section], rva: u32) -> Option<usize> {
    sections.iter().find(|s| rva >= s.va && rva < s.va.saturating_add(s.size)).map(|s| (rva - s.va + s.raw) as usize)
}

fn c_string(b: &[u8], o: usize) -> Option<String> {
    let rest = b.get(o..)?;
    let end = rest.iter().position(|&c| c == 0)?;
    String::from_utf8(rest[..end].to_vec()).ok()
}

/// DLL names imported by a PE file (lowercase, sorted, unique).
pub fn imported_dlls(b: &[u8]) -> Result<Vec<String>, String> {
    if b.get(0..2) != Some(b"MZ") {
        return Err("not a Windows program (no MZ header)".into());
    }
    let pe = u32_at(b, 0x3c).ok_or("truncated")? as usize;
    if b.get(pe..pe + 4) != Some(b"PE\0\0") {
        return Err("no PE signature".into());
    }
    let coff = pe + 4;
    let sections_n = u16_at(b, coff + 2).ok_or("truncated")? as usize;
    let opt_size = u16_at(b, coff + 16).ok_or("truncated")? as usize;
    let opt = coff + 20;
    let dirs = match u16_at(b, opt).ok_or("truncated")? {
        0x20b => opt + 112, // PE32+
        0x10b => opt + 96,  // PE32
        m => return Err(format!("unknown optional header magic {m:#x}")),
    };
    let sec_table = opt + opt_size;
    let sections: Vec<Section> = (0..sections_n)
        .map(|i| {
            let s = sec_table + i * 40;
            let vsize = u32_at(b, s + 8)?;
            let rsize = u32_at(b, s + 16)?;
            Some(Section { va: u32_at(b, s + 12)?, size: vsize.max(rsize), raw: u32_at(b, s + 20)? })
        })
        .collect::<Option<_>>()
        .ok_or("truncated section table")?;

    let mut names = Vec::new();
    // Import table: directory 1, 20-byte descriptors, name RVA at +12.
    if let Some(rva) = u32_at(b, dirs + 8).filter(|&r| r != 0) {
        let mut o = rva_to_offset(&sections, rva).ok_or("import table outside sections")?;
        loop {
            let desc = b.get(o..o + 20).ok_or("truncated import table")?;
            if desc.iter().all(|&x| x == 0) {
                break;
            }
            let name_rva = u32_at(b, o + 12).ok_or("truncated")?;
            let off = rva_to_offset(&sections, name_rva).ok_or("import name outside sections")?;
            names.push(c_string(b, off).ok_or("bad import name")?);
            o += 20;
        }
    }
    // Delay-load table: directory 13, 32-byte descriptors, name RVA at +4.
    if let Some(rva) = u32_at(b, dirs + 13 * 8).filter(|&r| r != 0) {
        let mut o = rva_to_offset(&sections, rva).ok_or("delay import table outside sections")?;
        loop {
            let desc = b.get(o..o + 32).ok_or("truncated delay import table")?;
            if desc.iter().all(|&x| x == 0) {
                break;
            }
            let name_rva = u32_at(b, o + 4).ok_or("truncated")?;
            let off = rva_to_offset(&sections, name_rva).ok_or("delay import name outside sections")?;
            names.push(c_string(b, off).ok_or("bad delay import name")?);
            o += 32;
        }
    }
    let mut names: Vec<String> = names.into_iter().map(|n| n.to_ascii_lowercase()).collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// DLLs that ship with every Windows 10 installation.
const SYSTEM_DLLS: &[&str] = &[
    "advapi32.dll",
    "bcrypt.dll",
    "bcryptprimitives.dll",
    "cfgmgr32.dll",
    "combase.dll",
    "comctl32.dll",
    "comdlg32.dll",
    "crypt32.dll",
    "d3d11.dll",
    "d3d12.dll",
    "d3dcompiler_47.dll",
    "dbghelp.dll",
    "dwmapi.dll",
    "dxgi.dll",
    "gdi32.dll",
    "hid.dll",
    "imm32.dll",
    "iphlpapi.dll",
    "kernel32.dll",
    "msvcrt.dll",
    "ncrypt.dll",
    "ntdll.dll",
    "ole32.dll",
    "oleaut32.dll",
    "opengl32.dll",
    "pdh.dll",
    "powrprof.dll",
    "propsys.dll",
    "psapi.dll",
    "rpcrt4.dll",
    "secur32.dll",
    "setupapi.dll",
    "shcore.dll",
    "shell32.dll",
    "shlwapi.dll",
    "uiautomationcore.dll",
    "user32.dll",
    "userenv.dll",
    "uxtheme.dll",
    "version.dll",
    "winmm.dll",
    "ws2_32.dll",
    "xinput1_4.dll",
    "xinput9_1_0.dll",
];

/// Why a DLL would be a problem on a clean machine, or `None` if it's part of Windows.
pub fn problem(dll: &str) -> Option<String> {
    let d = dll.to_ascii_lowercase();
    if d.starts_with("vcruntime")
        || d.starts_with("msvcp")
        || d.starts_with("ucrtbase")
        || d.starts_with("api-ms-win-crt-")
    {
        return Some(format!("{d} is the Visual C++ runtime; build with the static CRT"));
    }
    if d.starts_with("api-ms-win-core-") || d.starts_with("api-ms-win-") || SYSTEM_DLLS.contains(&d.as_str()) {
        return None;
    }
    Some(format!("{d} is not part of Windows 10; add it to the allowlist only if it is"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny PE32+ image: one section holding an import descriptor for `kernel32.dll`
    /// and a delay-load descriptor for `VCRUNTIME140.dll`.
    fn fake_pe() -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0..2].copy_from_slice(b"MZ");
        b[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        let coff = 0x84;
        b[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes()); // sections
        b[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes()); // optional header size
        let opt = coff + 20;
        b[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        let dirs = opt + 112;
        let (sec_va, sec_raw) = (0x1000u32, 0x200u32);
        // Import dir -> descriptor at VA 0x1000; delay dir -> descriptor at VA 0x1040.
        b[dirs + 8..dirs + 12].copy_from_slice(&sec_va.to_le_bytes());
        b[dirs + 104..dirs + 108].copy_from_slice(&(sec_va + 0x40).to_le_bytes());
        let st = opt + 240;
        b[st..st + 5].copy_from_slice(b".idat");
        b[st + 8..st + 12].copy_from_slice(&0x200u32.to_le_bytes());
        b[st + 12..st + 16].copy_from_slice(&sec_va.to_le_bytes());
        b[st + 16..st + 20].copy_from_slice(&0x200u32.to_le_bytes());
        b[st + 20..st + 24].copy_from_slice(&sec_raw.to_le_bytes());
        let raw = sec_raw as usize;
        // Import descriptor: name RVA at +12 -> 0x1100. Then a zero descriptor.
        b[raw + 12..raw + 16].copy_from_slice(&(sec_va + 0x100).to_le_bytes());
        // Delay descriptor at +0x40: attributes 1, name RVA at +4 -> 0x1120. Then zeros.
        b[raw + 0x40..raw + 0x44].copy_from_slice(&1u32.to_le_bytes());
        b[raw + 0x44..raw + 0x48].copy_from_slice(&(sec_va + 0x120).to_le_bytes());
        b[raw + 0x100..raw + 0x10d].copy_from_slice(b"KERNEL32.dll\0");
        b[raw + 0x120..raw + 0x131].copy_from_slice(b"VCRUNTIME140.dll\0");
        b
    }

    #[test]
    fn reads_normal_and_delay_imports() {
        assert_eq!(imported_dlls(&fake_pe()).unwrap(), vec!["kernel32.dll", "vcruntime140.dll"]);
    }

    #[test]
    fn rejects_non_pe() {
        assert!(imported_dlls(b"\x7fELF").is_err());
        let mut b = fake_pe();
        b[0x80] = b'X';
        assert!(imported_dlls(&b).is_err());
    }

    #[test]
    fn allowlist() {
        assert!(problem("KERNEL32.dll").is_none());
        assert!(problem("api-ms-win-core-synch-l1-2-0.dll").is_none());
        assert!(problem("VCRUNTIME140.dll").unwrap().contains("static CRT"));
        assert!(problem("api-ms-win-crt-runtime-l1-1-0.dll").unwrap().contains("static CRT"));
        assert!(problem("SDL2.dll").is_some());
    }
}
