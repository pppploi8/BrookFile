//! 电子书模块内部共用的小工具。只放「多处必须得到同一结果」的实现，
//! 避免同一算法在 handler 与扫描线程里各写一份后悄悄分叉。

use std::io::{BufReader, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

/// 源文件的 sha256 与字节数。
///
/// 两处用途必须一致：扫描时写入 `books.sha256`，读取时用它判断源文件是否被替换。
/// 任何一处算法变了，另一处就会把所有书判成 `content_changed`。
pub fn file_hash_and_size(file_path: &Path) -> Result<(String, i64), String> {
    let file = std::fs::File::open(file_path).map_err(|e| e.to_string())?;
    let file_size = file.metadata().map_err(|e| e.to_string())?.len() as i64;

    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok((hex::encode(hasher.finalize()), file_size))
}
