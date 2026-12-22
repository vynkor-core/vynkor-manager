//! Check the staged executable against the macOS host architecture before
//! swapping it into the plugin directory.

use std::io::{self, Read, Seek, SeekFrom};

const ARM64: u32 = 0x0100_000c;
const X86_64: u32 = 0x0100_0007;
const EXECUTABLE: u32 = 2;

fn mach_executable_at(file: &mut (impl Read + Seek), offset: u64, cpu: u32) -> io::Result<bool> {
    file.seek(SeekFrom::Start(offset))?;
    let mut header = [0; 32];
    file.read_exact(&mut header)?;
    // Both supported Mac architectures use little-endian 64-bit Mach-O.
    Ok(header[..4] == [0xcf, 0xfa, 0xed, 0xfe]
        && u32::from_le_bytes(header[4..8].try_into().unwrap()) == cpu
        && u32::from_le_bytes(header[12..16].try_into().unwrap()) == EXECUTABLE)
}

fn contains_arch(file: &mut (impl Read + Seek), cpu: u32) -> io::Result<bool> {
    let total = file.seek(SeekFrom::End(0))?;
    file.seek(SeekFrom::Start(0))?;
    let mut head = [0; 8];
    file.read_exact(&mut head)?;
    let wide = match head[..4] {
        [0xca, 0xfe, 0xba, 0xbe] => false,
        [0xca, 0xfe, 0xba, 0xbf] => true,
        _ => return mach_executable_at(file, 0, cpu),
    };
    let count = u32::from_be_bytes(head[4..8].try_into().unwrap());
    let width = if wide { 32 } else { 20 };
    if count == 0 || count > 64 {
        return Ok(false);
    }
    let table_end = 8 + u64::from(count) * width as u64;
    for index in 0..count {
        let mut slice = [0; 32];
        file.seek(SeekFrom::Start(8 + u64::from(index) * width as u64))?;
        file.read_exact(&mut slice[..width])?;
        if u32::from_be_bytes(slice[..4].try_into().unwrap()) != cpu {
            continue;
        }
        let (offset, size) = if wide {
            (
                u64::from_be_bytes(slice[8..16].try_into().unwrap()),
                u64::from_be_bytes(slice[16..24].try_into().unwrap()),
            )
        } else {
            (
                u64::from(u32::from_be_bytes(slice[8..12].try_into().unwrap())),
                u64::from(u32::from_be_bytes(slice[12..16].try_into().unwrap())),
            )
        };
        if offset >= table_end
            && size >= 32
            && offset.checked_add(size).is_some_and(|end| end <= total)
            && mach_executable_at(file, offset, cpu)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(target_os = "macos")]
pub(crate) fn verify(path: &std::path::Path) -> Result<(), crate::error::VynmError> {
    use crate::error::VynmError;
    let arch = std::env::consts::ARCH;
    let cpu = match arch {
        "aarch64" => ARM64,
        "x86_64" => X86_64,
        _ => {
            return Err(VynmError::InvalidInput(format!(
                "Unsupported macOS architecture: {arch}"
            )))
        }
    };
    let mut file = std::fs::File::open(path)?;
    if contains_arch(&mut file, cpu).unwrap_or(false) {
        Ok(())
    } else {
        Err(VynmError::InvalidInput(format!(
            "Plugin executable {} is not a native macOS {arch} Mach-O executable",
            path.display()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn thin(cpu: u32) -> [u8; 32] {
        let mut bytes = [0; 32];
        bytes[..4].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
        bytes[4..8].copy_from_slice(&cpu.to_le_bytes());
        bytes[12..16].copy_from_slice(&EXECUTABLE.to_le_bytes());
        bytes
    }

    #[test]
    fn rejects_elf_and_other_architecture() {
        assert!(contains_arch(&mut Cursor::new(thin(ARM64)), ARM64).unwrap());
        assert!(!contains_arch(&mut Cursor::new(thin(X86_64)), ARM64).unwrap());
        let mut elf = [0; 32];
        elf[..4].copy_from_slice(b"\x7fELF");
        assert!(!contains_arch(&mut Cursor::new(elf), ARM64).unwrap());
    }

    #[test]
    fn universal_slice_must_match_the_table() {
        let mut bytes = vec![0; 96];
        bytes[..8].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 1]);
        bytes[8..12].copy_from_slice(&ARM64.to_be_bytes());
        bytes[16..20].copy_from_slice(&64u32.to_be_bytes());
        bytes[20..24].copy_from_slice(&32u32.to_be_bytes());
        bytes[64..96].copy_from_slice(&thin(ARM64));
        assert!(contains_arch(&mut Cursor::new(&bytes), ARM64).unwrap());
        bytes[64..96].copy_from_slice(&thin(X86_64));
        assert!(!contains_arch(&mut Cursor::new(&bytes), ARM64).unwrap());
        bytes[16..20].copy_from_slice(&96u32.to_be_bytes());
        assert!(!contains_arch(&mut Cursor::new(&bytes), ARM64).unwrap());
    }
}
