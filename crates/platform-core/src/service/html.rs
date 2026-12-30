//! Validate project HTML before sending headers. Only a small page is buffered
//! in full. For large pages we scan, then stream from the same open descriptor.
use super::{file_body, files, header, ApiError, IntoResponse, Response};
use crate::io_lifetime::IoLifetime;
use std::{fs::File, io::Read};
use tokio::sync::OwnedRwLockReadGuard;

const HTML_MAX: u64 = 500_000_000;
const CHUNK: usize = 64 * 1024;

fn check_size(size: u64) -> Result<(), ApiError> {
    if size > HTML_MAX {
        return Err(ApiError::new(
            "REQUEST_TOO_LARGE",
            "Project HTML exceeds the 500 MB limit",
        ));
    }
    Ok(())
}

fn invalid_utf8() -> ApiError {
    ApiError::new("INVALID_PROJECT", "Project HTML must be UTF-8")
}

// Match the previous case-insensitive "<head" followed by the first '>'.
// Keep a possible partial tag name or a partial UTF-8 character for the
// next read. No line-length or head-position limit on single-file bundles.
fn scan(file: &mut File, size: u64, lifetime: &IoLifetime) -> Result<u64, ApiError> {
    let mut buffer = vec![0; CHUNK + 8];
    let mut carry = 0;
    let mut offset = 0;
    let mut in_head = false;
    let mut insertion = None;
    while offset < size {
        lifetime.check_open()?;
        let n = (size - offset).min(CHUNK as u64) as usize;
        let used = carry + n;
        file.read_exact(&mut buffer[carry..used])
            .map_err(files::error)?;
        let text = match std::str::from_utf8(&buffer[..used]) {
            Ok(text) => text,
            Err(e) if e.error_len().is_none() => {
                std::str::from_utf8(&buffer[..e.valid_up_to()]).map_err(|_| invalid_utf8())?
            }
            Err(_) => return Err(invalid_utf8()),
        };
        let base = offset - carry as u64;
        let mut consumed = text.len();
        if insertion.is_none() {
            let mut start = 0;
            if !in_head {
                for (i, _) in text.match_indices('<') {
                    let rest = &text.as_bytes()[i..];
                    if rest.len() < 5 {
                        consumed = i;
                        break;
                    }
                    if rest[..5].eq_ignore_ascii_case(b"<head") {
                        in_head = true;
                        start = i + 5;
                        break;
                    }
                }
            }
            if in_head {
                if let Some(end) = text[start..].find('>') {
                    insertion = Some(base + (start + end + 1) as u64);
                }
            }
        }
        buffer.copy_within(consumed..used, 0);
        carry = used - consumed;
        offset += n as u64;
    }
    std::str::from_utf8(&buffer[..carry]).map_err(|_| invalid_utf8())?;
    Ok(insertion.unwrap_or(0))
}

pub(super) async fn response(
    mut file: File,
    meta: String,
    lease: OwnedRwLockReadGuard<()>,
    lifetime: &IoLifetime,
) -> Result<Response, ApiError> {
    let before = file.metadata().map_err(files::error)?;
    let size = before.len();
    check_size(size)?;
    if size <= CHUNK as u64 {
        let mut bytes = vec![0; size as usize];
        file.read_exact(&mut bytes).map_err(files::error)?;
        let mut html = String::from_utf8(bytes).map_err(|_| invalid_utf8())?;
        let lower = html.to_ascii_lowercase();
        let pos = lower
            .find("<head")
            .and_then(|i| lower[i..].find('>').map(|n| i + n + 1))
            .unwrap_or(0);
        html.insert_str(pos, &meta);
        return Ok(([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response());
    }

    let lifetime = lifetime.clone();
    let task = lifetime.admit()?.hold(move || {
        let pos = scan(&mut file, size, &lifetime)?;
        let after = file.metadata().map_err(files::error)?;
        check_size(after.len())?;
        if after.len() != size || after.modified().ok() != before.modified().ok() {
            return Err(ApiError::new(
                "FILE_IDENTITY_CHANGED",
                "Project HTML changed while loading",
            ));
        }
        let length = size + meta.len() as u64;
        let body = file_body(file, 0, size, Some((pos, meta)), lease, &lifetime)?;
        let mut response = body.into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            "text/html; charset=utf-8".parse().unwrap(),
        );
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, length.into());
        Ok(response)
    });
    tokio::task::spawn_blocking(move || task.run_blocking())
        .await
        .map_err(|_| ApiError::new("NATIVE_IO_FAILED", "Cannot prepare project HTML"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use std::io::{Seek, Write};
    use std::sync::Arc;
    use tokio::sync::RwLock;

    async fn serve(file: File) -> Result<Response, ApiError> {
        let gate = Arc::new(RwLock::new(())).read_owned().await;
        response(file, "<meta>".into(), gate, &IoLifetime::default()).await
    }

    fn page(bytes: &[u8]) -> File {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(bytes).unwrap();
        file.rewind().unwrap();
        file
    }

    #[tokio::test]
    async fn html_injection_handles_chunk_boundaries_and_missing_head() {
        for (padding, suffix, position) in [
            (CHUNK - 3, "<HeAd lang='zh'>正文", 16),
            (CHUNK - 1, "鲸鱼<head>", 12),
            (CHUNK - 6, "<head>标题", 6),
            (CHUNK + 1, "正文<he", 0),
            (CHUNK + 1, "<head>", 6),
        ] {
            let mut text = " ".repeat(padding) + suffix;
            let reply = serve(page(text.as_bytes())).await.unwrap();
            text.insert_str(if position == 0 { 0 } else { padding + position }, "<meta>");
            assert_eq!(
                reply.headers()[header::CONTENT_LENGTH],
                text.len().to_string()
            );
            assert_eq!(to_bytes(reply.into_body(), text.len()).await.unwrap(), text);
        }
    }

    #[tokio::test]
    async fn html_rejects_invalid_tail_before_sending_any_bytes() {
        for tail in [&[0xff][..], &[0xe4, 0xb8]] {
            let mut text = b"<head>".to_vec();
            text.resize(CHUNK + 1, b' ');
            text.extend_from_slice(tail);
            assert_eq!(
                serve(page(&text)).await.unwrap_err().code,
                "INVALID_PROJECT"
            );
        }
    }

    #[tokio::test]
    async fn html_limit_counts_input_only() {
        check_size(500_000_000).unwrap();
        let file = page(b"<head>");
        file.set_len(500_000_001).unwrap();
        assert_eq!(serve(file).await.unwrap_err().code, "REQUEST_TOO_LARGE");
    }

    #[tokio::test]
    #[ignore = "Streams a 500 MB sparse file for explicit boundary verification"]
    async fn html_at_limit_streams_to_completion() {
        use http_body_util::BodyExt;
        let file = page(b"<head>");
        file.set_len(500_000_000).unwrap();
        let response = serve(file).await.unwrap();
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "500000006");
        let mut body = response.into_body();
        let mut received = 0;
        while let Some(frame) = body.frame().await {
            let bytes = frame.unwrap().into_data().unwrap();
            if received == 0 {
                assert!(bytes.starts_with(b"<head><meta>"));
            }
            assert!(bytes.len() <= CHUNK + 6);
            received += bytes.len();
        }
        assert_eq!(received, 500_000_006);
    }
}
