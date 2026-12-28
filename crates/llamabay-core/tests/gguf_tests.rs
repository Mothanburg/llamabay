use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use llamabay_core::gguf::{find_sibling_mmproj, read_gguf_summary};
use tempfile::tempdir;

fn write_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_gguf_str(buf: &mut Vec<u8>, s: &str) {
    write_u64(buf, s.len() as u64);
    buf.extend_from_slice(s.as_bytes());
}

fn write_synthetic_gguf(path: &Path, arch: &str, layers: u32, ctx: u32, is_vision: bool) {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"GGUF");
    write_u32(&mut buf, 3); // version 3
    write_u64(&mut buf, 42); // tensor_count
    // 6 KV entries (including a large string array + scalar array to verify skipping)
    write_u64(&mut buf, 6);

    // 1. general.architecture (STRING = 8)
    write_gguf_str(&mut buf, "general.architecture");
    write_u32(&mut buf, 8);
    write_gguf_str(&mut buf, arch);

    // 2. tokenizer.ggml.tokens (ARRAY = 9 of STRING = 8, 500 items)
    write_gguf_str(&mut buf, "tokenizer.ggml.tokens");
    write_u32(&mut buf, 9);
    write_u32(&mut buf, 8);
    write_u64(&mut buf, 500);
    for i in 0..500 {
        write_gguf_str(&mut buf, &format!("tok_{i}"));
    }

    // 3. tokenizer.ggml.scores (ARRAY = 9 of FLOAT32 = 6, 500 items)
    write_gguf_str(&mut buf, "tokenizer.ggml.scores");
    write_u32(&mut buf, 9);
    write_u32(&mut buf, 6);
    write_u64(&mut buf, 500);
    for _ in 0..500 {
        buf.extend_from_slice(&0.5f32.to_le_bytes());
    }

    // 4. general.file_type (UINT32 = 4 -> 15 = Q4_K_M)
    write_gguf_str(&mut buf, "general.file_type");
    write_u32(&mut buf, 4);
    write_u32(&mut buf, 15);

    // 5. <arch>.block_count (UINT32 = 4)
    write_gguf_str(&mut buf, &format!("{arch}.block_count"));
    write_u32(&mut buf, 4);
    write_u32(&mut buf, layers);

    // 6. <arch>.context_length OR clip.has_vision_encoder
    if is_vision {
        write_gguf_str(&mut buf, "clip.has_vision_encoder");
        write_u32(&mut buf, 7); // BOOL
        buf.push(1);
    } else {
        write_gguf_str(&mut buf, &format!("{arch}.context_length"));
        write_u32(&mut buf, 4);
        write_u32(&mut buf, ctx);
    }

    let mut f = File::create(path).expect("create synthetic gguf");
    f.write_all(&buf).expect("write gguf");
}

#[test]
fn reads_synthetic_gguf_v3_and_skips_arrays() {
    let dir = tempdir().unwrap();
    let model = dir.path().join("qwen3-32b-q4_k_m.gguf");
    write_synthetic_gguf(&model, "qwen3", 64, 32768, false);

    let summary = read_gguf_summary(&model).expect("parse gguf");
    assert_eq!(summary.version, 3);
    assert_eq!(summary.tensor_count, 42);
    assert_eq!(summary.architecture.as_deref(), Some("qwen3"));
    assert_eq!(summary.file_type_label.as_deref(), Some("Q4_K_M"));
    assert_eq!(summary.block_count, Some(64));
    assert_eq!(summary.context_length, Some(32768));
    assert_eq!(summary.formatted_context().as_deref(), Some("32K"));
    assert!(!summary.is_mmproj);
}

#[test]
fn finds_sibling_mmproj_ranked_by_similarity() {
    let dir = tempdir().unwrap();
    let model = dir.path().join("qwen3-vl-8b-q4.gguf");
    let mmproj_match = dir.path().join("qwen3-vl-8b-mmproj-f16.gguf");
    let mmproj_other = dir.path().join("other-mmproj.gguf");
    let unrelated = dir.path().join("notes.txt");

    write_synthetic_gguf(&model, "qwen3vl", 36, 32768, false);
    write_synthetic_gguf(&mmproj_match, "clip", 24, 0, true);
    write_synthetic_gguf(&mmproj_other, "clip", 12, 0, true);
    fs::write(&unrelated, "hello").unwrap();

    let matches = find_sibling_mmproj(&model);
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0], mmproj_match);
    assert_eq!(matches[1], mmproj_other);
}

#[test]
fn rejects_excessive_array_depth_and_count() {
    let dir = tempdir().unwrap();
    for count in [1, u64::MAX] {
        let mut buf = b"GGUF".to_vec();
        write_u32(&mut buf, 3);
        write_u64(&mut buf, 0);
        write_u64(&mut buf, 1);
        write_gguf_str(&mut buf, "unused");
        write_u32(&mut buf, 9);
        for _ in 0..12 {
            write_u32(&mut buf, 9);
            write_u64(&mut buf, count);
        }
        let path = dir.path().join("array.gguf");
        fs::write(&path, buf).unwrap();
        assert_eq!(
            read_gguf_summary(&path).unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
    }
}
