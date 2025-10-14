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
                    println!(
                        "❌ NOT optimized for streaming: mdat before moov"
                    );
                    println!("   mdat position: {} bytes (should be after moov)", self.atoms[d].offset);
                    println!("   moov position: {} bytes (should be first)", self.atoms[m].offset);
                    println!("   ⚠️  File will not stream properly - moov atom must be moved to beginning");
                }
            }
            (Some(_), None) => println!("✅ No mdat found (metadata-only file)"),
            (None, Some(_)) => println!("❌ No moov atom found (invalid MP4)"),
            (None, None) => println!("❌ No moov or mdat atoms found (not a valid MP4)"),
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
