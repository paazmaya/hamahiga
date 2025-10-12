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
    size: u32,
    name: String,
}

impl Mp4Parser {
    pub fn new(file: File) -> Result<Self> {
        Ok(Mp4Parser {
            file,
            atoms: Vec::new(),
        })
    }

    pub fn parse_atoms(&mut self) -> Result<()> {
        let file_size = self.file.seek(SeekFrom::End(0))?;
        self.file.seek(SeekFrom::Start(0))?;

        let mut offset = 0u64;

        while offset < file_size {
            self.file.seek(SeekFrom::Start(offset))?;

            let mut size_bytes = [0u8; 4];
            self.file.read_exact(&mut size_bytes)?;

            let size = u32::from_be_bytes(size_bytes);

            if size < 8 {
                return Err(anyhow!("Invalid atom size at offset {}", offset));
            }

            let mut name_bytes = [0u8; 4];
            self.file.read_exact(&mut name_bytes)?;

            let name = String::from_utf8_lossy(&name_bytes).to_string();

            self.atoms.push(Atom { offset, size, name });

            offset += size as u64;
        }

        Ok(())
    }

    pub fn print_summary(&self) -> Result<()> {
        println!("Top-level atoms:");
        for atom in &self.atoms {
            println!(
                "  Offset: {:10} | Size: {:10} | Type: {}",
                atom.offset, atom.size, atom.name
            );
        }
        Ok(())
    }

    pub fn print_detailed(&self) -> Result<()> {
        println!();
        println!("=== Streaming Analysis ===");

        let moov_idx = self.atoms.iter().position(|a| a.name == "moov");
        let mdat_idx = self.atoms.iter().position(|a| a.name == "mdat");

        match (moov_idx, mdat_idx) {
            (Some(m), Some(d)) => {
                if m < d {
                    println!("✅ Optimized: moov before mdat");
                } else {
                    println!(
                        "❌ Not optimized: mdat at {} before moov at {}",
                        self.atoms[d].offset, self.atoms[m].offset
                    );
                }
            }
            (Some(_), None) => println!("✅ No mdat found (metadata-only file)"),
            (None, _) => println!("❌ No moov atom found"),
        }

        Ok(())
    }

    pub fn is_optimized(&self) -> bool {
        let moov_idx = self.atoms.iter().position(|a| a.name == "moov");
        let mdat_idx = self.atoms.iter().position(|a| a.name == "mdat");

        match (moov_idx, mdat_idx) {
            (Some(m), Some(d)) => m < d,
            (Some(_), None) => true,
            _ => false,
        }
    }
}
