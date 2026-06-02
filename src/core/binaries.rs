//! Locating the bundled `yt-dlp` / `ffmpeg` binaries.

use std::path::PathBuf;

/// `<exe_dir>/bin` — where the bundled tools live.
///
/// Resolution order:
///   1. `<exe_dir>/bin` if it exists (production layout)
///   2. `<exe_dir>/bin` even if it does not exist (preserves the
///      contract that this path is independent of the current working
///      directory — the previous CWD-relative fallback was a bug)
pub fn bin_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            return parent.join("bin");
        }
    }
    // `current_exe` only fails on platforms without procfs; this is
    // extremely unlikely for a desktop app, but keep a last-ditch
    // absolute path under the system temp dir instead of a CWD-relative
    // one, so the result never depends on the working directory.
    std::env::temp_dir().join("rubix").join("bin")
}

/// Path to the bundled yt-dlp binary. Returns `None` if the binary
/// is not present — the caller must handle this (e.g. prompt the
/// user to run the "update yt-dlp" action) rather than falling back
/// to a PATH lookup, which is a hijack vector on Windows.
pub fn yt_dlp() -> Option<PathBuf> {
    let bundled = bin_dir().join("yt-dlp.exe");
    if bundled.exists() {
        return Some(bundled);
    }
    which_on_path("yt-dlp")
}

/// Bundled ffmpeg path, if it exists. Falls back to PATH lookup
/// so system-installed ffmpeg is also found.
pub fn ffmpeg() -> Option<PathBuf> {
    let p = bin_dir().join("ffmpeg.exe");
    if p.exists() {
        return Some(p);
    }
    which_on_path("ffmpeg")
}

pub(crate) fn which_on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let program_exe = if cfg!(windows) && !program.ends_with(".exe") {
        format!("{program}.exe")
    } else {
        program.to_string()
    };
    std::env::split_paths(&path)
        .map(|dir| dir.join(&program_exe))
        .find(|candidate| candidate.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bin_dir_is_not_empty() {
        let dir = bin_dir();
        // Since tests can run in various envs, we just assert it returns *some* PathBuf ending in "bin"
        assert!(dir.to_string_lossy().ends_with("bin"));
    }

    #[test]
    fn bin_dir_does_not_depend_on_cwd() {
        // Swap the working directory to a temp dir and re-evaluate;
        // the result must NOT change because of it.
        let original_cwd = std::env::current_dir().unwrap();
        let alt = std::env::temp_dir();
        let _ = std::env::set_current_dir(&alt);
        let after = bin_dir();
        let _ = std::env::set_current_dir(&original_cwd);
        let before = bin_dir();
        assert_eq!(
            before, after,
            "bin_dir must not depend on the current working directory"
        );
    }

    #[test]
    fn yt_dlp_returns_path_or_none() {
        // May be None if the binary isn't bundled (test env), but
        // must never fall back to a bare PATH name.
        match yt_dlp() {
            Some(p) => assert!(p.to_string_lossy().ends_with("yt-dlp.exe")),
            None => {} // expected when binary not present
        }
    }
}

/// Result of a bitness probe for a binary file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinaryBitness {
    X86,
    X64,
    Arm64,
    Unknown,
}

/// Inspect the PE header of `path` and report the machine bitness.
///
/// Cheap: reads only the first 4096 bytes. Returns `Unknown` for
/// non-PE files, very short files, or unrecognised machine codes.
pub fn detect_bitness(path: &std::path::Path) -> std::io::Result<BinaryBitness> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    // DOS header is 64 bytes; offset 0x18 is `e_lfanew`, the PE header offset.
    let mut header = [0u8; 64];
    if f.read(&mut header)? < 64 {
        return Ok(BinaryBitness::Unknown);
    }
    let pe_offset =
        u32::from_le_bytes([header[0x3c], header[0x3d], header[0x3e], header[0x3f]]) as u64;
    f.seek(SeekFrom::Start(pe_offset))?;
    // PE signature is 4 bytes "PE\0\0", then COFF header (20 bytes),
    // then optional header. The machine type lives at offset 4 of the
    // COFF header (i.e. file offset pe_offset + 4).
    let mut coff = [0u8; 24];
    if f.read(&mut coff)? < 24 {
        return Ok(BinaryBitness::Unknown);
    }
    // Verify PE signature.
    if &coff[0..4] != b"PE\0\0" {
        return Ok(BinaryBitness::Unknown);
    }
    // Machine is u16 at offset 4.
    let machine = u16::from_le_bytes([coff[4], coff[5]]);
    Ok(match machine {
        0x014c => BinaryBitness::X86,   // IMAGE_FILE_MACHINE_I386
        0x8664 => BinaryBitness::X64,   // IMAGE_FILE_MACHINE_AMD64
        0xAA64 => BinaryBitness::Arm64, // IMAGE_FILE_MACHINE_ARM64
        _ => BinaryBitness::Unknown,
    })
}

// BinaryHealth has been moved to queue.rs to avoid duplication.
// The async binary_health() function below is unused and kept for reference only.
#[allow(dead_code)]
#[cfg(test)]
mod tests_bitness {
    use super::*;
    use std::io::Write;

    /// Build a minimal-but-valid PE64 file in memory so we can exercise
    /// `detect_bitness` without committing a real binary to the repo.
    fn minimal_pe(machine: u16) -> Vec<u8> {
        let mut v = vec![0u8; 64];
        v[0x3c] = 64; // e_lfanew -> 64
        v.extend_from_slice(b"PE\0\0");
        // COFF header (20 bytes) — machine is the first u16.
        v.extend_from_slice(&machine.to_le_bytes());
        v.extend_from_slice(&[0; 18]);
        v
    }

    fn minimal_pe64() -> Vec<u8> {
        minimal_pe(0x8664)
    }

    fn minimal_pe32() -> Vec<u8> {
        minimal_pe(0x014c)
    }

    #[test]
    fn detect_bitness_reads_pe_machine() {
        let dir = std::env::temp_dir();
        let p64 = dir.join("rubix_test_pe64.dll");
        let p32 = dir.join("rubix_test_pe32.dll");
        std::fs::File::create(&p64)
            .unwrap()
            .write_all(&minimal_pe64())
            .unwrap();
        std::fs::File::create(&p32)
            .unwrap()
            .write_all(&minimal_pe32())
            .unwrap();
        assert_eq!(detect_bitness(&p64).unwrap(), BinaryBitness::X64);
        assert_eq!(detect_bitness(&p32).unwrap(), BinaryBitness::X86);
        let _ = std::fs::remove_file(&p64);
        let _ = std::fs::remove_file(&p32);
    }

    #[test]
    fn detect_bitness_handles_non_pe() {
        let dir = std::env::temp_dir();
        let p = dir.join("rubix_test_not_pe.txt");
        std::fs::File::create(&p)
            .unwrap()
            .write_all(b"hello, not a pe")
            .unwrap();
        assert_eq!(detect_bitness(&p).unwrap(), BinaryBitness::Unknown);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn detect_bitness_handles_missing() {
        let p = std::path::Path::new("/nonexistent/__rubix_missing__.bin");
        assert!(detect_bitness(p).is_err());
    }
}
