// ============================================================================
// src/mp4_parser.rs - MP4 Structure Parser
// ============================================================================

use anyhow::{Result, anyhow};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

pub struct Mp4Parser {
    file: File,
    atoms: Vec<Atom>,
}

#[derive(Debug, Clone)]
struct Atom {
    offset: u64,
    size: u64,
    name: String,
}

impl Mp4Parser {
    pub fn new(file: File) -> Self {
        Self {
            atoms: Vec::new(),
            file,
        }
    }

    pub fn parse_atoms(&mut self) -> Result<()> {
        let file_size = self.file.seek(SeekFrom::End(0))?;
        self.file.seek(SeekFrom::Start(0))?;
        self.atoms.clear();

        let mut offset = 0u64;

        while offset < file_size {
            let remaining = file_size - offset;
            if remaining < 8 {
                return Err(anyhow!(
                    "Truncated atom header at offset {offset}: only {remaining} bytes remain"
                ));
            }

            self.file.seek(SeekFrom::Start(offset))?;

            let mut header = [0u8; 8];
            self.file.read_exact(&mut header)?;
            let size_field = u32::from_be_bytes(header[..4].try_into()?);
            let name_bytes = &header[4..];
            let (size, base_header) = match size_field {
                0 => (remaining, 8),
                1 => {
                    if remaining < 16 {
                        return Err(anyhow!("Truncated extended atom header at offset {offset}"));
                    }
                    let mut extended = [0; 8];
                    self.file.read_exact(&mut extended)?;
                    (u64::from_be_bytes(extended), 16)
                }
                size => (u64::from(size), 8),
            };
            let header_size = base_header + if name_bytes == b"uuid" { 16 } else { 0 };
            if size < header_size {
                return Err(anyhow!("Invalid atom size {size} at offset {offset}"));
            }

            let atom_end = checked_atom_end(offset, size)?;
            if atom_end > file_size {
                return Err(anyhow!(
                    "Atom at offset {offset} declares {size} bytes, but only {remaining} bytes remain"
                ));
            }

            let name = String::from_utf8_lossy(name_bytes).into_owned();
            if name == "moov" && self.atoms.iter().any(|atom| atom.name == "moov") {
                return Err(anyhow!("Duplicate moov atom at offset {offset}"));
            }

            self.atoms.push(Atom { offset, size, name });

            offset = atom_end;
        }

        Ok(())
    }

    pub fn print_summary(&self) {
        println!("Top-level atoms:");
        for atom in &self.atoms {
            println!(
                "  Offset: {:10} | Size: {:10} | Type: {}",
                atom.offset, atom.size, atom.name
            );
        }
    }

    pub fn print_detailed(&self) {
        println!();
        println!("=== Streaming Analysis ===");

        let moov_idx = self.atoms.iter().position(|a| a.name == "moov");
        let mdat_idx = self.atoms.iter().position(|a| a.name == "mdat");
        let ftyp_idx = self.atoms.iter().position(|a| a.name == "ftyp");

        // Check file type
        if let Some(f) = ftyp_idx {
            println!("File type: Present at offset {}", self.atoms[f].offset);
        } else {
            println!("⚠️  Warning: No ftyp atom (may not be valid MP4)");
        }

        // Check streaming optimization
        match (moov_idx, mdat_idx) {
            (Some(m), Some(d)) => {
                if m < d {
                    println!("✅ Optimized for streaming: moov before mdat");
                    println!("   moov position: {} bytes", self.atoms[m].offset);
                    println!("   mdat position: {} bytes", self.atoms[d].offset);
                    println!("   Metadata overhead: {} bytes", self.atoms[m].size);
                } else {
                    println!("❌ NOT optimized for streaming: mdat before moov");
                    println!(
                        "   mdat position: {} bytes (should be after moov)",
                        self.atoms[d].offset
                    );
                    println!(
                        "   moov position: {} bytes (should be first)",
                        self.atoms[m].offset
                    );
                    println!(
                        "   ⚠️  File will not stream properly - moov atom must be moved to beginning"
                    );
                }
            }
            (Some(_), None) => println!("✅ No mdat found (metadata-only file)"),
            (None, Some(_)) => println!("❌ No moov atom found (invalid MP4)"),
            (None, None) => println!("❌ No moov or mdat atoms found (not a valid MP4)"),
        }
    }

    pub fn is_optimized(&self) -> bool {
        let moov_idx = self.atoms.iter().position(|a| a.name == "moov");
        let mdat_idx = self.atoms.iter().position(|a| a.name == "mdat");

        match (moov_idx, mdat_idx) {
            (Some(m), Some(d)) => m < d,
            _ => false,
        }
    }
}

fn checked_atom_end(offset: u64, size: u64) -> Result<u64> {
    offset
        .checked_add(size)
        .ok_or_else(|| anyhow!("Atom size overflows at offset {offset}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_atom(name: &[u8; 4], payload_len: usize) -> Vec<u8> {
        let total_size = (8 + payload_len) as u32;
        let mut buf = Vec::with_capacity(total_size as usize);
        buf.extend_from_slice(&total_size.to_be_bytes());
        buf.extend_from_slice(name);
        buf.resize(total_size as usize, 0u8);
        buf
    }

    fn write_temp_mp4(tag: &str, bytes: &[u8]) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("hamahiga_{tag}_{nanos}.mp4"));
        let mut file = File::create(&path).unwrap();
        file.write_all(bytes).unwrap();
        path
    }

    #[test]
    fn detects_optimized_mp4_when_moov_precedes_mdat() {
        let mut data = Vec::new();
        data.extend_from_slice(&make_atom(b"ftyp", 8));
        data.extend_from_slice(&make_atom(b"moov", 16));
        data.extend_from_slice(&make_atom(b"mdat", 32));

        let path = write_temp_mp4("optimized", &data);
        let file = File::open(&path).unwrap();
        let mut parser = Mp4Parser::new(file);
        parser.parse_atoms().unwrap();

        assert!(parser.is_optimized());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn detects_unoptimized_mp4_when_mdat_precedes_moov() {
        let mut data = Vec::new();
        data.extend_from_slice(&make_atom(b"ftyp", 8));
        data.extend_from_slice(&make_atom(b"mdat", 32));
        data.extend_from_slice(&make_atom(b"moov", 16));

        let path = write_temp_mp4("unoptimized", &data);
        let file = File::open(&path).unwrap();
        let mut parser = Mp4Parser::new(file);
        parser.parse_atoms().unwrap();

        assert!(!parser.is_optimized());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_metadata_only_and_invalid_atom_orders() {
        for (name, payload, expected) in [
            (b"moov", 0, false),
            (b"mdat", 0, false),
            (b"free", 0, false),
        ] {
            let path = write_temp_mp4("special-order", &make_atom(name, payload));
            let mut parser = Mp4Parser::new(File::open(&path).unwrap());
            parser.parse_atoms().unwrap();
            assert_eq!(parser.is_optimized(), expected);
            parser.print_summary();
            parser.print_detailed();
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn rejects_truncated_and_too_small_atoms() {
        for bytes in [
            &[0, 0, 0, 7, b'f', b'r', b'e', b'e'][..],
            &[0, 0][..],
            &[0, 0, 0, 16, b'm', b'o', b'o', b'v'][..],
            &[0, 0, 0, 1, b'm', b'o', b'o', b'v'][..],
            &[0, 0, 0, 1, b'm', b'o', b'o', b'v', 0, 0, 0, 0, 0, 0, 0, 15][..],
            &[0, 0, 0, 1, b'm', b'o', b'o', b'v', 0, 0, 0, 0, 0, 0, 0, 17][..],
            &[0, 0, 0, 0, b'u', b'u', b'i', b'd'][..],
        ] {
            let path = write_temp_mp4("invalid", bytes);
            let mut parser = Mp4Parser::new(File::open(&path).unwrap());
            assert!(parser.parse_atoms().is_err());
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn parses_extended_and_to_eof_boxes() {
        let bytes = [
            &[0, 0, 0, 1, b'm', b'o', b'o', b'v', 0, 0, 0, 0, 0, 0, 0, 16][..],
            &[0, 0, 0, 0, b'm', b'd', b'a', b't', 1, 2, 3][..],
        ]
        .concat();
        let path = write_temp_mp4("extended-and-eof", &bytes);
        let mut parser = Mp4Parser::new(File::open(&path).unwrap());
        parser.parse_atoms().unwrap();
        assert!(parser.is_optimized());
        assert_eq!(parser.atoms[1].offset, 16);
        assert_eq!(parser.atoms[1].size, 11);
        std::fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn seeks_past_an_extended_media_box_larger_than_four_gib() {
        let size = u64::from(u32::MAX) + 9;
        let path = write_temp_mp4("large-mdat", b"\0\0\0\x01mdat");
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        file.seek(SeekFrom::Start(8)).unwrap();
        file.write_all(&size.to_be_bytes()).unwrap();
        file.seek(SeekFrom::Start(size)).unwrap();
        file.write_all(&make_atom(b"moov", 0)).unwrap();

        let mut parser = Mp4Parser::new(file);
        parser.parse_atoms().unwrap();
        assert!(!parser.is_optimized());
        assert_eq!(parser.atoms[0].size, size);
        assert_eq!(parser.atoms[1].offset, size);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reparsing_clears_previous_atoms() {
        let path = write_temp_mp4(
            "reparse",
            &[make_atom(b"moov", 0), make_atom(b"mdat", 0)].concat(),
        );
        let mut parser = Mp4Parser::new(
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .unwrap(),
        );
        parser.parse_atoms().unwrap();
        assert!(parser.is_optimized());

        parser.file.set_len(2).unwrap();
        assert!(parser.parse_atoms().is_err());
        assert!(!parser.is_optimized());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_duplicate_moov_atoms() {
        let bytes = [
            make_atom(b"moov", 0),
            make_atom(b"mdat", 0),
            make_atom(b"moov", 0),
        ]
        .concat();
        let path = write_temp_mp4("duplicate-moov", &bytes);
        let mut parser = Mp4Parser::new(File::open(&path).unwrap());
        assert!(
            parser
                .parse_atoms()
                .unwrap_err()
                .to_string()
                .contains("Duplicate moov")
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn atom_end_checks_arithmetic_overflow() {
        assert_eq!(checked_atom_end(4, 8).unwrap(), 12);
        assert!(checked_atom_end(u64::MAX, 8).is_err());
    }
}
