//! Minimal, zero-dependency read-only GGUF v2/v3 header & metadata parser plus sibling `mmproj` matcher.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const MAX_KEY_BYTES: u64 = 1024;
const MAX_STRING_VALUE_BYTES: u64 = 16 * 1024;
const MAX_KV_ENTRIES: u64 = 100_000;

/// Compact model summary extracted from a local GGUF file header in < 2ms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GgufSummary {
    pub file_size_bytes: u64,
    pub version: u32,
    pub tensor_count: u64,
    pub architecture: Option<String>,
    pub name: Option<String>,
    pub file_type_label: Option<String>,
    pub block_count: Option<u64>,
    pub context_length: Option<u64>,
    pub embedding_length: Option<u64>,
    pub expert_count: Option<u64>,
    pub is_mmproj: bool,
}

impl GgufSummary {
    /// Human-readable file size like `16.4 GB` or `512 MB`.
    pub fn formatted_size(&self) -> String {
        const KIB: f64 = 1024.0;
        const MIB: f64 = KIB * 1024.0;
        const GIB: f64 = MIB * 1024.0;
        let bytes = self.file_size_bytes as f64;
        if bytes >= GIB {
            format!("{:.1} GiB", bytes / GIB)
        } else if bytes >= MIB {
            format!("{:.0} MiB", bytes / MIB)
        } else if bytes >= KIB {
            format!("{:.0} KiB", bytes / KIB)
        } else {
            format!("{} B", self.file_size_bytes)
        }
    }

    /// Compact context string like `32K` or `128K`.
    pub fn formatted_context(&self) -> Option<String> {
        let ctx = self.context_length?;
        if ctx >= 1024 && ctx.is_multiple_of(1024) {
            Some(format!("{}K", ctx / 1024))
        } else {
            Some(ctx.to_string())
        }
    }
}

#[derive(Debug)]
enum MetadataValue {
    String(String),
    Uint(u64),
    Bool(bool),
}

/// Read only the header and selected lightweight KV entries from a GGUF v2/v3 file.
pub fn read_gguf_summary(path: &Path) -> io::Result<GgufSummary> {
    let file = File::open(path)?;
    let file_size_bytes = file.metadata()?.len();
    let mut reader = BufReader::new(file.take(64 * 1024 * 1024));

    let mut magic = [0u8; 4];
    if file_size_bytes >= 4 {
        reader.read_exact(&mut magic)?;
    }
    if &magic != b"GGUF" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a GGUF file (bad magic)",
        ));
    }

    let version = read_u32(&mut reader)?;
    if version != 2 && version != 3 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported GGUF version: {version}"),
        ));
    }

    let tensor_count = read_u64(&mut reader)?;
    let kv_count = read_u64(&mut reader)?;
    if kv_count > MAX_KV_ENTRIES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("GGUF kv_count too large: {kv_count}"),
        ));
    }

    let mut interesting: HashMap<String, MetadataValue> = HashMap::new();

    for _ in 0..kv_count {
        let key = read_gguf_string(&mut reader, MAX_KEY_BYTES)?;
        let value_type = read_u32(&mut reader)?;

        if is_interesting_key(&key) {
            if let Some(val) = read_interesting_value(&mut reader, value_type)? {
                interesting.insert(key, val);
            }
        } else {
            skip_value(&mut reader, value_type, 0)?;
        }
    }

    let architecture = match interesting.get("general.architecture") {
        Some(MetadataValue::String(s)) => Some(s.clone()),
        _ => None,
    };
    let name = match interesting.get("general.name") {
        Some(MetadataValue::String(s)) => Some(s.clone()),
        _ => None,
    };
    let file_type_label = match interesting.get("general.file_type") {
        Some(MetadataValue::Uint(ft)) => Some(file_type_name(*ft as u32)),
        _ => None,
    };

    let arch_uint = |suffix: &str| -> Option<u64> {
        let arch = architecture.as_deref()?;
        let key = format!("{arch}.{suffix}");
        match interesting.get(&key) {
            Some(MetadataValue::Uint(v)) => Some(*v),
            _ => None,
        }
    };

    let block_count = arch_uint("block_count");
    let context_length = arch_uint("context_length");
    let embedding_length = arch_uint("embedding_length");
    let expert_count = arch_uint("expert_count");

    let has_vision = matches!(
        interesting.get("clip.has_vision_encoder"),
        Some(MetadataValue::Bool(true))
    );
    let has_audio = matches!(
        interesting.get("clip.has_audio_encoder"),
        Some(MetadataValue::Bool(true))
    );
    let is_mmproj = has_vision
        || has_audio
        || architecture
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case("clip") || a.eq_ignore_ascii_case("mmproj"));

    Ok(GgufSummary {
        file_size_bytes,
        version,
        tensor_count,
        architecture,
        name,
        file_type_label,
        block_count,
        context_length,
        embedding_length,
        expert_count,
        is_mmproj,
    })
}

/// Combined GGUF header summary and candidate sibling `mmproj` list produced in one background pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelInspection {
    pub summary: Option<GgufSummary>,
    pub sibling_mmproj: Vec<PathBuf>,
}

/// Inspect a local GGUF model file and search for sibling `mmproj` projectors.
pub fn inspect_model_file(model_path: &Path) -> ModelInspection {
    if !model_path.is_file() {
        return ModelInspection::default();
    }
    let summary = read_gguf_summary(model_path).ok();
    let sibling_mmproj = find_sibling_mmproj(model_path);
    ModelInspection {
        summary,
        sibling_mmproj,
    }
}

const MAX_FALLBACK_HEADER_SCAN_FILES: usize = 8;

/// Scan the directory of `model_path` for candidate sibling `mmproj` `.gguf` files,
/// ordered with the best match first.
///
/// Uses a two-phase strategy to avoid reading every GGUF file in large or network-mounted
/// directories: filename-matched candidates (`mmproj`, `projector`, `clip`) are inspected first,
/// and header-only fallback scanning runs only when no filename matched and the directory holds
/// at most 8 sibling `.gguf` files.
pub fn find_sibling_mmproj(model_path: &Path) -> Vec<PathBuf> {
    let Some(dir) = model_path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let model_stem = model_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut name_candidates: Vec<(String, PathBuf)> = Vec::new();
    let mut other_gguf: Vec<(String, PathBuf)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if path == model_path || !path.is_file() {
            continue;
        }
        let is_gguf = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
        if !is_gguf {
            continue;
        }

        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if fname.contains("mmproj") || fname.contains("projector") || fname.contains("clip") {
            name_candidates.push((fname, path));
        } else {
            other_gguf.push((fname, path));
        }
    }

    let mut scored: Vec<(usize, PathBuf)> = Vec::new();

    for (fname, path) in name_candidates.iter().take(32) {
        let header_matches = read_gguf_summary(path).is_ok_and(|s| s.is_mmproj);
        let strict_mmproj = fname.contains("mmproj");
        if !strict_mmproj && !header_matches {
            continue;
        }
        let shared_prefix = common_prefix_len(&model_stem, fname);
        let bonus =
            (if header_matches { 1000 } else { 0 }) + (if strict_mmproj { 500 } else { 250 });
        scored.push((bonus + shared_prefix, path.clone()));
    }

    if scored.is_empty() && other_gguf.len() <= MAX_FALLBACK_HEADER_SCAN_FILES {
        for (fname, path) in &other_gguf {
            if read_gguf_summary(path).is_ok_and(|s| s.is_mmproj) {
                let shared_prefix = common_prefix_len(&model_stem, fname);
                scored.push((1000 + shared_prefix, path.clone()));
            }
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, p)| p).collect()
}

fn common_prefix_len(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

fn is_interesting_key(key: &str) -> bool {
    matches!(
        key,
        "general.architecture"
            | "general.name"
            | "general.file_type"
            | "clip.has_vision_encoder"
            | "clip.has_audio_encoder"
    ) || key.ends_with(".block_count")
        || key.ends_with(".context_length")
        || key.ends_with(".embedding_length")
        || key.ends_with(".expert_count")
}

fn read_interesting_value<R: Read>(
    reader: &mut R,
    value_type: u32,
) -> io::Result<Option<MetadataValue>> {
    match value_type {
        0 => Ok(Some(MetadataValue::Uint(read_u8(reader)? as u64))),
        1 => {
            let v = read_u8(reader)? as i8;
            Ok((v >= 0).then_some(MetadataValue::Uint(v as u64)))
        }
        2 => Ok(Some(MetadataValue::Uint(read_u16(reader)? as u64))),
        3 => {
            let v = read_u16(reader)? as i16;
            Ok((v >= 0).then_some(MetadataValue::Uint(v as u64)))
        }
        4 => Ok(Some(MetadataValue::Uint(read_u32(reader)? as u64))),
        5 => {
            let v = read_u32(reader)? as i32;
            Ok((v >= 0).then_some(MetadataValue::Uint(v as u64)))
        }
        7 => Ok(Some(MetadataValue::Bool(read_u8(reader)? != 0))),
        8 => Ok(Some(MetadataValue::String(read_gguf_string(
            reader,
            MAX_STRING_VALUE_BYTES,
        )?))),
        10 => Ok(Some(MetadataValue::Uint(read_u64(reader)?))),
        11 => {
            let v = read_u64(reader)? as i64;
            Ok((v >= 0).then_some(MetadataValue::Uint(v as u64)))
        }
        _ => {
            skip_value(reader, value_type, 0)?;
            Ok(None)
        }
    }
}

fn scalar_size(value_type: u32) -> Option<u64> {
    match value_type {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4..=6 => Some(4),
        10..=12 => Some(8),
        _ => None,
    }
}

fn skip_value<R: Read>(reader: &mut R, value_type: u32, depth: u8) -> io::Result<()> {
    if let Some(sz) = scalar_size(value_type) {
        skip_bytes(reader, sz)?;
        return Ok(());
    }
    match value_type {
        8 => {
            let len = read_u64(reader)?;
            skip_bytes(reader, len)?;
            Ok(())
        }
        9 => {
            let elem_type = read_u32(reader)?;
            let count = read_u64(reader)?;
            if depth >= 8 || count > 16_000_000 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "GGUF array exceeds inspection limits",
                ));
            }
            if let Some(sz) = scalar_size(elem_type) {
                let total = count
                    .checked_mul(sz)
                    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "array overflow"))?;
                skip_bytes(reader, total)?;
            } else {
                for _ in 0..count {
                    skip_value(reader, elem_type, depth + 1)?;
                }
            }
            Ok(())
        }
        other => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unknown GGUF value type {other}"),
        )),
    }
}

fn skip_bytes<R: Read>(reader: &mut R, mut bytes: u64) -> io::Result<()> {
    let mut buf = [0; 4096];
    while bytes > 0 {
        let count = bytes.min(buf.len() as u64) as usize;
        reader.read_exact(&mut buf[..count])?;
        bytes -= count as u64;
    }
    Ok(())
}

fn read_gguf_string<R: Read>(reader: &mut R, max_len: u64) -> io::Result<String> {
    let len = read_u64(reader)?;
    if len > max_len {
        skip_bytes(reader, len)?;
        return Ok(String::new());
    }
    let mut buf = vec![0u8; len as usize];
    reader.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn read_u8<R: Read>(r: &mut R) -> io::Result<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b)?;
    Ok(b[0])
}

fn read_u16<R: Read>(r: &mut R) -> io::Result<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32<R: Read>(r: &mut R) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64<R: Read>(r: &mut R) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn file_type_name(ft: u32) -> String {
    match ft {
        0 => "F32",
        1 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        7 => "Q8_0",
        8 => "Q5_0",
        9 => "Q5_1",
        10 => "Q2_K",
        11 => "Q3_K_S",
        12 => "Q3_K_M",
        13 => "Q3_K_L",
        14 => "Q4_K_S",
        15 => "Q4_K_M",
        16 => "Q5_K_S",
        17 => "Q5_K_M",
        18 => "Q6_K",
        19 => "IQ2_XXS",
        20 => "IQ2_XS",
        21 => "Q2_K_S",
        22 => "IQ3_XS",
        23 => "IQ3_XXS",
        24 => "IQ1_S",
        25 => "IQ4_NL",
        26 => "IQ3_S",
        27 => "IQ3_M",
        28 => "IQ2_S",
        29 => "IQ2_M",
        30 => "IQ4_XS",
        31 => "IQ1_M",
        32 => "BF16",
        36 => "TQ1_0",
        37 => "TQ2_0",
        38 => "MXFP4_MOE",
        other => return format!("FT_{other}"),
    }
    .to_string()
}
